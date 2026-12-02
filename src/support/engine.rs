use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use super::cookies::CookieStore;
use super::headers::{BrowserHeaders, set_header};
use super::http_date::parse_http_date;
use super::random::random_int;
use super::sanitize::strip_url_queries;
use super::value::{float_to_int, int_to_float, uint_to_float};
use super::{
    Clock, HttpRequest, HttpResponse, HttpTransport, Stats, TransportError, TransportRequest,
    TransportResponse,
};
use crate::error::{Error, Result};

const MAX_REDIRECTS: u32 = 5;
const MAX_RETRY_AFTER_MILLISECONDS: u64 = 60_000;

/// Resilience options of an [`HttpEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineSettings {
    /// Extra attempts after a transport error, 403, 429 or 5xx.
    pub max_retries: u32,
    /// Base for exponential backoff in milliseconds.
    pub retry_delay_milliseconds: u64,
    /// Headers merged over the browser headers.
    pub default_headers: BTreeMap<String, String>,
    /// Delay between operations in milliseconds.
    pub request_delay_milliseconds: u64,
    /// Random extra delay (0 to this value) added to the request delay.
    pub request_delay_jitter_milliseconds: u64,
    /// Maximum number of HTTP attempts until the stats are reset, `0` for unlimited.
    pub max_requests_per_window: u64,
}

#[derive(Debug, Default)]
struct State {
    operation_count: u64,
    stats: Stats,
    cookies: CookieStore,
}

enum Outcome {
    Done(Result<TransportResponse>),
    Redirect(TransportRequest),
    Retry(u64),
}

/// Shared transport logic. Every request of the client goes through it.
///
/// It owns the browser headers, the inter-operation delay, retry with exponential backoff,
/// `Retry-After` handling, manual redirects, per-host session cookies, the request window and
/// the stats.
pub struct HttpEngine {
    transport: Arc<dyn HttpTransport>,
    clock: Arc<dyn Clock>,
    settings: EngineSettings,
    state: Mutex<State>,
}

impl std::fmt::Debug for HttpEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpEngine")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl HttpEngine {
    /// Creates an engine on top of a transport and a clock.
    #[must_use]
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        clock: Arc<dyn Clock>,
        settings: EngineSettings,
    ) -> Self {
        Self {
            transport,
            clock,
            settings,
            state: Mutex::new(State::default()),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Request statistics since creation or the last [`HttpEngine::reset_stats`].
    #[must_use]
    pub fn stats(&self) -> Stats {
        self.state().stats.clone()
    }

    /// Zeroes the stats, which also reopens the request window.
    pub fn reset_stats(&self) {
        let mut state = self.state();
        state.operation_count = 0;
        state.stats = Stats::default();
    }

    /// Clears the session cookies and counts a session reset.
    pub fn reset_session(&self) {
        let mut state = self.state();
        state.cookies.clear();
        state.stats.session_resets += 1;
    }

    /// Counts a retry that happened above the engine, such as the single re-login after an
    /// expired session.
    pub fn record_retry(&self) {
        self.state().stats.retries += 1;
    }

    /// Current unix time in seconds according to the clock.
    #[must_use]
    pub fn now(&self) -> f64 {
        self.clock.now()
    }

    /// The cookie jar as `{host: {name: {value, path}}}`.
    #[must_use]
    pub fn export_cookies(&self) -> Value {
        self.state().cookies.to_value()
    }

    /// Replaces the cookie jar with an export; returns `false` when the shape is invalid.
    pub fn import_cookies(&self, cookies: &Value) -> bool {
        self.state().cookies.replace_with(cookies)
    }

    /// Sleeps through the clock and adds to `total_sleep_ms`.
    pub async fn sleep_milliseconds(&self, milliseconds: u64) {
        if milliseconds == 0 {
            return;
        }

        self.clock.sleep_milliseconds(milliseconds).await;
        self.state().stats.total_sleep_ms += uint_to_float(milliseconds);
    }

    /// Sends a request, following redirects (at most 5) and retrying as configured.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] when no response arrived, [`Error::RequestLimit`] when the
    /// request window is exhausted, and an HTTP flavoured error for non-success statuses.
    pub async fn send(&self, request: TransportRequest) -> Result<TransportResponse> {
        self.apply_request_delay().await;
        self.state().operation_count += 1;

        let mut request = request;
        let mut attempt: u32 = 0;
        let mut redirect_count: u32 = 0;

        loop {
            attempt += 1;
            self.track_request_attempt()?;

            let outcome = match self.transport.send(self.build_http_request(&request)).await {
                Ok(response) => {
                    self.capture_cookies(&request.url, &response);
                    self.evaluate_response(&request, redirect_count, attempt, response)
                }
                Err(error) => self.evaluate_transport_error(&request, attempt, &error),
            };

            match outcome {
                Outcome::Done(result) => return result,
                Outcome::Redirect(next) => {
                    request = next;
                    redirect_count += 1;
                    attempt = 0;
                }
                Outcome::Retry(retry_after) => self.apply_retry_delay(attempt, retry_after).await,
            }
        }
    }

    fn capture_cookies(&self, url: &str, response: &HttpResponse) {
        let now = self.clock.now();
        self.state()
            .cookies
            .capture(url, &response.header_all("set-cookie"), now);
    }

    fn evaluate_transport_error(
        &self,
        request: &TransportRequest,
        attempt: u32,
        error: &TransportError,
    ) -> Outcome {
        if request.retry && attempt <= self.settings.max_retries {
            self.state().stats.retries += 1;

            return Outcome::Retry(0);
        }

        self.state().stats.failures += 1;

        Outcome::Done(Err(Error::Transport {
            message: format!(
                "Ista {} request failed: {}",
                request.step,
                strip_url_queries(&error.message)
            ),
            step: request.step.clone(),
        }))
    }

    fn evaluate_response(
        &self,
        request: &TransportRequest,
        redirect_count: u32,
        attempt: u32,
        response: HttpResponse,
    ) -> Outcome {
        let status = response.status;

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            return self.evaluate_redirect(request, redirect_count, &response);
        }

        if request.retry && should_retry_status(status) && attempt <= self.settings.max_retries {
            if status == 403 {
                self.reset_session();
            }

            self.state().stats.retries += 1;

            return Outcome::Retry(self.retry_after_milliseconds(status, &response));
        }

        if (200..300).contains(&status) {
            self.state().stats.successes += 1;

            return Outcome::Done(Ok(TransportResponse {
                status,
                body: response.body,
                url: request.url.clone(),
            }));
        }

        if status >= 500 {
            self.state().stats.failures += 1;
        } else {
            self.state().stats.content_failures += 1;
        }

        Outcome::Done(Err(self.status_error(request, status, &response)))
    }

    fn evaluate_redirect(
        &self,
        request: &TransportRequest,
        redirect_count: u32,
        response: &HttpResponse,
    ) -> Outcome {
        let status = response.status;
        let location = response.header("location").map_or("", str::trim);

        if location.is_empty() {
            self.state().stats.failures += 1;

            return Outcome::Done(Err(Error::http(
                format!(
                    "Ista {} request was redirected (HTTP {status}) without a Location header.",
                    request.step
                ),
                status,
                &request.step,
            )));
        }

        if redirect_count >= MAX_REDIRECTS {
            self.state().stats.failures += 1;

            return Outcome::Done(Err(Error::http(
                format!(
                    "Ista {} request exceeded the redirect limit of {MAX_REDIRECTS}.",
                    request.step
                ),
                status,
                &request.step,
            )));
        }

        let target = reqwest::Url::parse(&request.url)
            .and_then(|base| base.join(location))
            .map_or_else(|_| location.to_owned(), |resolved| resolved.to_string());

        Outcome::Redirect(request.redirected_to(target, status))
    }

    fn status_error(
        &self,
        request: &TransportRequest,
        status: u16,
        response: &HttpResponse,
    ) -> Error {
        let message = format!("Ista {} request failed with HTTP {status}.", request.step);
        let step = &request.step;

        match status {
            425 => Error::not_ready(message, step, self.retry_after_seconds(response)),
            429 => Error::rate_limit(message, step, self.retry_after_seconds(response)),
            410 => Error::Gone {
                message,
                status,
                step: step.clone(),
            },
            404 => Error::NotFound {
                message,
                status,
                step: step.clone(),
            },
            _ => Error::http(message, status, step),
        }
    }

    fn build_http_request(&self, request: &TransportRequest) -> HttpRequest {
        let mut headers = BrowserHeaders::for_request(request, &self.settings.default_headers);

        let cookie_header = self.state().cookies.header_for(&request.url);
        if let Some(cookie_header) = cookie_header {
            set_header(&mut headers, "Cookie", &cookie_header);
        }

        let body = request.form_params.as_ref().map_or_else(
            || request.json_payload.as_ref().map(Value::to_string),
            |fields| {
                set_header(
                    &mut headers,
                    "Content-Type",
                    "application/x-www-form-urlencoded",
                );
                Some(encode_form(fields))
            },
        );

        HttpRequest {
            method: request.method,
            url: request.url.clone(),
            headers,
            body,
        }
    }

    fn track_request_attempt(&self) -> Result<()> {
        let now = self.clock.now();
        let limit = self.settings.max_requests_per_window;

        let exceeded = {
            let mut state = self.state();
            state.stats.requests += 1;
            state.stats.last_request_at = Some(now);

            let exceeded = limit > 0 && state.stats.requests > limit;
            if exceeded {
                state.stats.failures += 1;
            }

            exceeded
        };

        if exceeded {
            return Err(Error::RequestLimit {
                message: "Ista request window limit exceeded; call reset_stats() before sending more requests."
                    .to_owned(),
            });
        }

        Ok(())
    }

    async fn apply_request_delay(&self) {
        if self.state().operation_count == 0 || self.settings.request_delay_milliseconds == 0 {
            return;
        }

        let jitter_limit =
            i64::try_from(self.settings.request_delay_jitter_milliseconds).unwrap_or(i64::MAX);
        let jitter = u64::try_from(random_int(0, jitter_limit)).unwrap_or(0);

        self.sleep_milliseconds(
            self.settings
                .request_delay_milliseconds
                .saturating_add(jitter),
        )
        .await;
    }

    async fn apply_retry_delay(&self, attempt: u32, retry_after_milliseconds: u64) {
        let backoff = if self.settings.retry_delay_milliseconds > 0 {
            let factor = 1_u64 << attempt.saturating_sub(1).min(30);
            let base_delay = i64::try_from(
                self.settings
                    .retry_delay_milliseconds
                    .saturating_mul(factor),
            )
            .unwrap_or(i64::MAX);
            let jitter = base_delay / 4;

            u64::try_from((base_delay + random_int(-jitter, jitter)).max(0)).unwrap_or(0)
        } else {
            0
        };

        self.sleep_milliseconds(backoff.max(retry_after_milliseconds))
            .await;
    }

    fn retry_after_milliseconds(&self, status: u16, response: &HttpResponse) -> u64 {
        if status != 429 && status != 503 {
            return 0;
        }

        self.retry_after_seconds(response).map_or(0, |seconds| {
            seconds
                .saturating_mul(1000)
                .min(MAX_RETRY_AFTER_MILLISECONDS)
        })
    }

    fn retry_after_seconds(&self, response: &HttpResponse) -> Option<u64> {
        let value = response.header("retry-after").map(str::trim)?;

        if value.is_empty() {
            return None;
        }

        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(value.parse::<u64>().unwrap_or(u64::MAX));
        }

        let timestamp = parse_http_date(value)?;
        let seconds_ahead = (int_to_float(timestamp) - self.clock.now()).ceil().max(0.0);

        u64::try_from(float_to_int(seconds_ahead)).ok()
    }
}

fn should_retry_status(status: u16) -> bool {
    status == 403 || status == 429 || status >= 500
}

fn encode_form(fields: &[(String, String)]) -> String {
    reqwest::Url::parse("http://form.invalid/")
        .map(|mut url| {
            url.query_pairs_mut()
                .extend_pairs(fields.iter().map(|(name, value)| (name, value)));
            url.query().unwrap_or_default().to_owned()
        })
        .unwrap_or_default()
}
