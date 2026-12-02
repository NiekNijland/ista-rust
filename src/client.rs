use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};
use time::Date;
use time::macros::format_description;

use crate::config::Config;
use crate::data::{
    ConsumptionAverageResult, ConsumptionValuesResult, MonthlyConsumptionResult, Profile, Settings,
    UserValuesResult,
};
use crate::error::{Error, Result};
use crate::support::{
    Authenticator, Cache, CacheStore, Clock, EngineSettings, HttpEngine, HttpTransport,
    PortalPages, ReqwestTransport, Session, Stats, TokioClock, TransportRequest,
};

const BASE_URL: &str = "https://mijn.ista.nl";
const USER_VALUES_URL: &str = "https://mijn.ista.nl/api/Values/UserValues";
const CONSUMPTION_AVERAGES_URL: &str = "https://mijn.ista.nl/api/Values/ConsumptionAverages";
const CONSUMPTION_VALUES_URL: &str = "https://mijn.ista.nl/api/Values/ConsumptionValues";
const MONTH_VALUES_URL: &str = "https://mijn.ista.nl/api/Consumption/MonthValues";
const REFRESH_URL: &str = "https://mijn.ista.nl/api/Authorization/RefreshToken";
const PROFILE_URL: &str = "https://mijn.ista.nl/profile";
const SETTINGS_URL: &str = "https://mijn.ista.nl/Settings";
const PORTAL_HOST: &str = "mijn.ista.nl";
const REFRESH_INTERVAL_SECONDS: f64 = 600.0;
const MONTH_VALUES_INITIAL_DELAY_MILLISECONDS: u64 = 2000;
const MONTH_VALUES_MAX_DELAY_MILLISECONDS: u64 = 15_000;

/// Operations offered by an Ista client.
///
/// Implemented by [`Ista`] and, with the `testing` feature, by `testing::FakeIsta`. Accept a
/// generic `C: IstaClient` in application code to swap in the fake. Import the trait to call the
/// methods on an [`Ista`].
pub trait IstaClient: Send + Sync {
    /// Customers (dwellings), billing services, billing periods, the current and comparison
    /// period with all meters, temperatures and the user key.
    fn get_user_values(&self) -> impl Future<Output = Result<UserValuesResult>> + Send;

    /// Normalised building average ("gebouw gemiddelde") per billing service. `language` is the
    /// portal language code, `"nl"` by default in the portal.
    fn get_consumption_averages(
        &self,
        cuid: &str,
        start: Date,
        end: Date,
        language: &str,
    ) -> impl Future<Output = Result<ConsumptionAverageResult>> + Send;

    /// Month-by-month history with per-room device readings and the building average. Polls while
    /// the server answers HTTP 425.
    fn get_monthly_consumption(
        &self,
        cuid: &str,
    ) -> impl Future<Output = Result<MonthlyConsumptionResult>> + Send;

    /// Consumption of one billing period; use the values of `ConsumptionPeriod::billing_periods`
    /// for `year`, `start` and `end`.
    fn get_consumption_values(
        &self,
        cuid: &str,
        year: i64,
        start: &str,
        end: &str,
    ) -> impl Future<Output = Result<ConsumptionValuesResult>> + Send;

    /// Reads the account profile (name, username, e-mail, phone). Read-only; the password is
    /// never returned.
    fn get_profile(&self) -> impl Future<Output = Result<Profile>> + Send;

    /// Reads the server-side settings (display language and the available languages). Read-only.
    fn get_settings(&self) -> impl Future<Output = Result<Settings>> + Send;

    /// Extends the session, as the portal does every ten minutes. The client also does this on
    /// its own.
    fn refresh_session(&self) -> impl Future<Output = Result<()>> + Send;

    /// Request statistics since creation or the last [`IstaClient::reset_stats`].
    fn stats(&self) -> Stats;

    /// Zeroes the statistics, which also reopens the request window.
    fn reset_stats(&self);

    /// Clears the session cookies held by the client and the cached session.
    fn reset_session(&self);
}

#[derive(Debug, Default)]
struct ClientState {
    session: Option<Session>,
    session_from_cache: bool,
    last_refresh_at: f64,
}

/// Async client for the Ista portal at `mijn.ista.nl`.
///
/// The login chain is unverified against the live site (see the README). Calls are meant to be
/// made one at a time: the session handling does not coordinate concurrent re-logins.
///
/// ```no_run
/// use ista::{Ista, IstaClient};
///
/// # async fn run() -> Result<(), ista::Error> {
/// let ista = Ista::new("your@email.com", "your-password")?;
///
/// let user_values = ista.get_user_values().await?;
///
/// if let Some(customer) = user_values.customers.first() {
///     for service in &customer.consumption.services {
///         println!("{} (previous year {})", service.total_now, service.total_previous);
///     }
/// }
/// # Ok(())
/// # }
/// ```
pub struct Ista {
    config: Config,
    engine: Arc<HttpEngine>,
    cache: CacheStore,
    authenticator: Authenticator,
    state: Mutex<ClientState>,
}

impl fmt::Debug for Ista {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ista")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Ista {
    /// Creates a client with the default [`Config`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`] when the HTTP client cannot be built.
    pub fn new<S: Into<String>, T: Into<String>>(username: S, password: T) -> Result<Self> {
        Self::builder(username, password).build()
    }

    /// Starts an [`IstaBuilder`].
    #[must_use]
    pub fn builder<S: Into<String>, T: Into<String>>(username: S, password: T) -> IstaBuilder {
        IstaBuilder {
            username: username.into(),
            password: password.into(),
            config: Config::default(),
            transport: None,
            cache: None,
            clock: None,
        }
    }

    /// The configuration of this client.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    fn state(&self) -> MutexGuard<'_, ClientState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn install_session(&self, session: &Session, from_cache: bool) {
        let mut state = self.state();
        state.session = Some(session.clone());
        state.session_from_cache = from_cache;
        state.last_refresh_at = session.created_at;
    }

    async fn session(&self) -> Result<Session> {
        let existing = self.state().session.clone();

        if let Some(session) = existing {
            return Ok(session);
        }

        let restored = self.authenticator.restore_cached_session();
        let from_cache = restored.is_some();
        let session = match restored {
            Some(session) => session,
            None => self.authenticator.login().await?,
        };

        self.install_session(&session, from_cache);

        Ok(session)
    }

    async fn fresh_session(&self) -> Result<Session> {
        let session = self.session().await?;
        let last_refresh_at = self.state().last_refresh_at;

        if self.engine.now() - last_refresh_at >= REFRESH_INTERVAL_SECONDS {
            let refreshed = self
                .engine
                .send(TransportRequest::api_get(REFRESH_URL, "RefreshToken"))
                .await;

            match refreshed {
                Ok(_) => self.authenticator.remember_session(&session),
                Err(error) if error.is_http() || matches!(error, Error::Transport { .. }) => {}
                Err(error) => return Err(error),
            }

            self.state().last_refresh_at = self.engine.now();
        }

        Ok(session)
    }

    async fn with_session<T, F, Fut>(&self, operation: F) -> Result<T>
    where
        F: Fn(Session) -> Fut + Send + Sync,
        Fut: Future<Output = Result<T>> + Send,
        T: Send,
    {
        let first = operation(self.fresh_session().await?).await;

        if !matches!(first, Err(Error::Http { status: 401, .. })) {
            return first;
        }

        self.engine.record_retry();
        {
            let mut state = self.state();
            state.session = None;
            state.session_from_cache = false;
        }
        self.authenticator.forget_cached_session();
        let session = self.authenticator.login().await?;
        self.install_session(&session, false);

        match operation(session).await {
            Err(error @ Error::Http { status: 401, .. }) => Err(Error::Authentication {
                message: format!(
                    "Ista authentication failed: the {} request was rejected with HTTP 401 right after a fresh login.",
                    error.step().unwrap_or("API")
                ),
                step: crate::support::AuthenticationStep::Session,
                status: Some(401),
                source: Some(Box::new(error)),
            }),
            other => other,
        }
    }

    async fn get_page(&self, step: &str, url: &str) -> Result<String> {
        let response = self
            .engine
            .send(TransportRequest::page(
                url,
                step,
                &format!("{BASE_URL}/Home"),
            ))
            .await?;

        let host = reqwest::Url::parse(&response.url)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_owned));

        if host.as_deref() != Some(PORTAL_HOST) {
            return Err(Error::http(
                format!(
                    "Ista {step} request was sent to the login page: the session is not valid."
                ),
                401,
                step,
            ));
        }

        Ok(response.body)
    }

    async fn post_json(
        &self,
        session: Session,
        step: &str,
        url: &str,
        payload: Value,
    ) -> Result<Value> {
        let response = self
            .engine
            .send(TransportRequest::api(
                url,
                step,
                payload,
                session.csrf_token,
            ))
            .await?;

        if response.status == 204 || response.body.trim().is_empty() {
            return Ok(json!({}));
        }

        let data: Value = serde_json::from_str(&response.body)
            .map_err(|e| Error::client(format!("Failed to decode API response: {e}")))?;

        match data {
            Value::Object(_) => Ok(data),
            Value::Array(_) => Ok(json!({})),
            _ => Err(Error::client("API did not return a valid response.")),
        }
    }

    async fn user_values(&self) -> Result<UserValuesResult> {
        const KEY: &str = "ista:user-values";

        if let Some(cached) = self
            .cache
            .fetch(KEY, |value| UserValuesResult::from_value(value).ok())
        {
            return Ok(cached);
        }

        let body = self
            .with_session(|session| async move {
                let body = self
                    .post_json(session, "UserValues", USER_VALUES_URL, json!({}))
                    .await?;
                let has_customers = body
                    .get("Cus")
                    .and_then(Value::as_array)
                    .is_some_and(|customers| !customers.is_empty());

                if !has_customers && self.state().session_from_cache {
                    return Err(Error::http(
                        "Ista UserValues request returned no customers for a cached session.",
                        401,
                        "UserValues",
                    ));
                }

                Ok(body)
            })
            .await?;

        let result = UserValuesResult::from_value(&body)?;
        self.cache.store(KEY, result.to_value());

        Ok(result)
    }

    async fn consumption_averages(
        &self,
        cuid: &str,
        start: Date,
        end: Date,
        language: &str,
    ) -> Result<ConsumptionAverageResult> {
        let start = format_iso_date(start)?;
        let end = format_iso_date(end)?;
        let key = format!("ista:consumption-averages:{cuid}:{start}:{end}");

        if let Some(cached) = self.cache.fetch(&key, |value| {
            Some(ConsumptionAverageResult::from_value(value))
        }) {
            return Ok(cached);
        }

        let payload = json!({
            "LANG": language,
            "Cuid": cuid,
            "PAR": {"start": start, "end": end, "cuid": cuid},
        });
        let body = self
            .with_session(|session| {
                self.post_json(
                    session,
                    "ConsumptionAverages",
                    CONSUMPTION_AVERAGES_URL,
                    payload.clone(),
                )
            })
            .await?;

        let result = ConsumptionAverageResult::from_value(&body);
        self.cache.store(&key, result.to_value());

        Ok(result)
    }

    async fn monthly_consumption(&self, cuid: &str) -> Result<MonthlyConsumptionResult> {
        let key = format!("ista:monthly-consumption:{cuid}");

        if let Some(cached) = self.cache.fetch(&key, |value| {
            Some(MonthlyConsumptionResult::from_value(value))
        }) {
            return Ok(cached);
        }

        let result = self.poll_month_values(cuid).await?;

        if result.is_complete() {
            self.cache.store(&key, result.to_value());
        }

        Ok(result)
    }

    async fn consumption_values(
        &self,
        cuid: &str,
        year: i64,
        start: &str,
        end: &str,
    ) -> Result<ConsumptionValuesResult> {
        let key = format!("ista:consumption-values:{cuid}:{year}:{start}:{end}");

        if let Some(cached) = self.cache.fetch(&key, |value| {
            Some(ConsumptionValuesResult::from_value(value))
        }) {
            return Ok(cached);
        }

        let payload = json!({
            "Cuid": cuid,
            "Billingperiod": {"y": year, "s": start, "e": end},
        });
        let body = self
            .with_session(|session| {
                self.post_json(
                    session,
                    "ConsumptionValues",
                    CONSUMPTION_VALUES_URL,
                    payload.clone(),
                )
            })
            .await?;

        let result = ConsumptionValuesResult::from_value(&body);
        self.cache.store(&key, result.to_value());

        Ok(result)
    }

    async fn poll_month_values(&self, cuid: &str) -> Result<MonthlyConsumptionResult> {
        let max_attempts = self.config.monthly_max_attempts;
        let payload = json!({"Cuid": cuid});
        let mut delay = MONTH_VALUES_INITIAL_DELAY_MILLISECONDS;
        let mut latest: Option<MonthlyConsumptionResult> = None;

        for attempt in 1..=max_attempts {
            let outcome = self
                .with_session(|session| {
                    self.post_json(session, "MonthValues", MONTH_VALUES_URL, payload.clone())
                })
                .await;

            let retry_after_seconds =
                match classify_month_values(outcome, attempt == max_attempts, latest.is_some())? {
                    MonthValuesStep::Complete(result) => return Ok(result),
                    MonthValuesStep::Partial(result) => {
                        latest = Some(result);
                        None
                    }
                    MonthValuesStep::NotReady(retry_after_seconds) => retry_after_seconds,
                };

            if attempt < max_attempts {
                let requested = retry_after_seconds
                    .unwrap_or(0)
                    .saturating_mul(1000)
                    .min(MONTH_VALUES_MAX_DELAY_MILLISECONDS);
                self.engine.sleep_milliseconds(delay.max(requested)).await;
                delay = delay
                    .saturating_mul(2)
                    .min(MONTH_VALUES_MAX_DELAY_MILLISECONDS);
            }
        }

        latest.ok_or_else(|| {
            Error::not_ready(
                "Ista MonthValues request did not deliver data within the allowed attempts.",
                "MonthValues",
                None,
            )
        })
    }

    async fn refresh(&self) -> Result<()> {
        let session = self.session().await?;

        self.engine
            .send(TransportRequest::api_get(REFRESH_URL, "RefreshToken"))
            .await?;
        self.state().last_refresh_at = self.engine.now();
        self.authenticator.remember_session(&session);

        Ok(())
    }
}

enum MonthValuesStep {
    Complete(MonthlyConsumptionResult),
    Partial(MonthlyConsumptionResult),
    NotReady(Option<u64>),
}

fn classify_month_values(
    outcome: Result<Value>,
    last_attempt: bool,
    has_partial: bool,
) -> Result<MonthValuesStep> {
    match outcome {
        Ok(body) => {
            let result = MonthlyConsumptionResult::from_value(&body);

            Ok(if result.is_complete() {
                MonthValuesStep::Complete(result)
            } else {
                MonthValuesStep::Partial(result)
            })
        }
        Err(error) if (has_partial || !last_attempt) && error.is_not_ready() => {
            Ok(MonthValuesStep::NotReady(error.retry_after_seconds()))
        }
        Err(error) => Err(error),
    }
}

fn format_iso_date(date: Date) -> Result<String> {
    date.format(format_description!("[year]-[month]-[day]"))
        .map_err(|e| Error::client(format!("Failed to format date: {e}")))
}

impl IstaClient for Ista {
    async fn get_user_values(&self) -> Result<UserValuesResult> {
        self.user_values().await
    }

    async fn get_consumption_averages(
        &self,
        cuid: &str,
        start: Date,
        end: Date,
        language: &str,
    ) -> Result<ConsumptionAverageResult> {
        self.consumption_averages(cuid, start, end, language).await
    }

    async fn get_monthly_consumption(&self, cuid: &str) -> Result<MonthlyConsumptionResult> {
        self.monthly_consumption(cuid).await
    }

    async fn get_consumption_values(
        &self,
        cuid: &str,
        year: i64,
        start: &str,
        end: &str,
    ) -> Result<ConsumptionValuesResult> {
        self.consumption_values(cuid, year, start, end).await
    }

    async fn get_profile(&self) -> Result<Profile> {
        let html = self
            .with_session(|_session| self.get_page("profile", PROFILE_URL))
            .await?;

        PortalPages::profile(&html)
    }

    async fn get_settings(&self) -> Result<Settings> {
        let html = self
            .with_session(|_session| self.get_page("settings", SETTINGS_URL))
            .await?;

        PortalPages::settings(&html)
    }

    async fn refresh_session(&self) -> Result<()> {
        self.refresh().await
    }

    fn stats(&self) -> Stats {
        self.engine.stats()
    }

    fn reset_stats(&self) {
        self.engine.reset_stats();
    }

    fn reset_session(&self) {
        self.engine.reset_session();
        {
            let mut state = self.state();
            state.session = None;
            state.session_from_cache = false;
        }
        self.authenticator.forget_cached_session();
    }
}

/// Builder for [`Ista`].
///
/// ```
/// use ista::{Config, Ista};
///
/// # fn main() -> Result<(), ista::Error> {
/// let ista = Ista::builder("user", "password")
///     .config(Config::new().with_max_retries(2))
///     .build()?;
///
/// assert_eq!(ista.config().max_retries, 2);
/// # Ok(())
/// # }
/// ```
pub struct IstaBuilder {
    username: String,
    password: String,
    config: Config,
    transport: Option<Arc<dyn HttpTransport>>,
    cache: Option<Arc<dyn Cache>>,
    clock: Option<Arc<dyn Clock>>,
}

impl fmt::Debug for IstaBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IstaBuilder")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl IstaBuilder {
    /// Sets the configuration.
    #[must_use]
    pub fn config(mut self, config: Config) -> Self {
        self.config = config;
        self
    }

    /// Replaces the default `reqwest` transport.
    #[must_use]
    pub fn transport(mut self, transport: Arc<dyn HttpTransport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Enables caching of responses and of the session (cookies and CSRF token).
    #[must_use]
    pub fn cache(mut self, cache: Arc<dyn Cache>) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Replaces the clock used for delays, backoff and polling.
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Validates the configuration and builds the client.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`] for an invalid configuration or when the HTTP client
    /// cannot be built.
    pub fn build(self) -> Result<Ista> {
        self.config.validate()?;

        let transport = match self.transport {
            Some(transport) => transport,
            None => Arc::new(ReqwestTransport::new(
                self.config.request_timeout_seconds,
                self.config.proxy_url.as_deref(),
            )?),
        };
        let clock = self.clock.unwrap_or_else(|| Arc::new(TokioClock));

        let engine = Arc::new(HttpEngine::new(
            transport,
            clock,
            EngineSettings {
                max_retries: self.config.max_retries,
                retry_delay_milliseconds: self.config.retry_delay_milliseconds,
                default_headers: self.config.default_headers.clone(),
                request_delay_milliseconds: self.config.request_delay_milliseconds,
                request_delay_jitter_milliseconds: self.config.request_delay_jitter_milliseconds,
                max_requests_per_window: self.config.max_requests_per_window,
            },
        ));
        let cache = CacheStore::new(self.cache, self.config.cache_ttl);
        let authenticator = Authenticator::new(
            Arc::<HttpEngine>::clone(&engine),
            cache.clone(),
            self.username,
            self.password,
        );

        Ok(Ista {
            config: self.config,
            engine,
            cache,
            authenticator,
            state: Mutex::new(ClientState::default()),
        })
    }
}
