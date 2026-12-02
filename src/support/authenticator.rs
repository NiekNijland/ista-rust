use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use super::html::{HtmlDocument, HtmlForm};
use super::{CacheStore, HttpEngine, Session, TransportRequest, TransportResponse};
use crate::error::{Error, Result};

const ENTRY_URL: &str = "https://mijn.ista.nl/home/login";
const SESSION_CACHE_KEY: &str = "ista:session";
const SESSION_MARKER_ID: &str = "__twj_";
const USER_KEY_ID: &str = "__ukey_";
const KEYCLOAK_FORM_ID: &str = "kc-form-login";
const TRUSTED_HOSTS: [&str; 2] = ["mijn.ista.nl", "login.ista.com"];

/// The step of the login flow an [`Error::Authentication`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthenticationStep {
    /// Fetching the Keycloak login page through `/home/login`.
    LoginPage,
    /// Posting the credentials.
    Credentials,
    /// Posting the `form_post` fields to `/signin-oidc`.
    OidcCallback,
    /// Reading the CSRF token from the authenticated page.
    Session,
}

impl AuthenticationStep {
    /// The label used in error messages, for example `login page`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoginPage => "login page",
            Self::Credentials => "credential submission",
            Self::OidcCallback => "OIDC callback",
            Self::Session => "session establishment",
        }
    }
}

impl fmt::Display for AuthenticationStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Logs in through the OpenID Connect flow of mijn.ista.nl:
///
/// 1. `GET /home/login` (browser navigation headers required) redirects to the Keycloak login
///    page on login.ista.com.
/// 2. The username and password are posted to the form action of that page.
/// 3. Keycloak answers with a `form_post` page; its hidden fields are posted to `/signin-oidc`,
///    which sets the session cookies and redirects to `/Home`.
/// 4. The `/Home` page carries the CSRF token in `<meta name="csrf-token">`. There is no JWT any
///    more: the session is the set of cookies held by the engine plus that CSRF token.
///
/// This login chain is unverified against the live site: the credential POST and the
/// `/signin-oidc` callback are only covered by offline tests shaped like the live flow.
/// Exceptions state the failing step and HTTP status, never credentials, cookies, tokens or
/// response bodies.
pub struct Authenticator {
    engine: Arc<HttpEngine>,
    cache: CacheStore,
    username: String,
    password: String,
}

impl fmt::Debug for Authenticator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authenticator").finish_non_exhaustive()
    }
}

impl Authenticator {
    /// Creates an authenticator that sends through `engine` and persists the session in `cache`.
    #[must_use]
    pub fn new<S: Into<String>, T: Into<String>>(
        engine: Arc<HttpEngine>,
        cache: CacheStore,
        username: S,
        password: T,
    ) -> Self {
        Self {
            engine,
            cache,
            username: username.into(),
            password: password.into(),
        }
    }

    /// Restores the cached session (cookies and CSRF token) when there is one, otherwise logs in.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Authentication`] when the login flow fails.
    pub async fn authenticate(&self) -> Result<Session> {
        match self.restore_cached_session() {
            Some(session) => Ok(session),
            None => self.login().await,
        }
    }

    /// Runs the full login flow, ignoring any cached session.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Authentication`] naming the failing step, or the transport errors of the
    /// underlying requests.
    pub async fn login(&self) -> Result<Session> {
        self.engine.reset_session();

        let login_page = self
            .request(
                TransportRequest::navigate(ENTRY_URL, "login page", None),
                AuthenticationStep::LoginPage,
            )
            .await?;
        let callback_page = self.submit_credentials(&login_page).await?;
        let home_page = if is_authenticated_page(&HtmlDocument::parse(&callback_page.body)) {
            callback_page
        } else {
            self.submit_oidc_callback(&callback_page).await?
        };

        let session = self.extract_session(&home_page.body)?;
        self.remember_session(&session);

        Ok(session)
    }

    /// Removes the cached session.
    pub fn forget_cached_session(&self) {
        self.cache.forget(SESSION_CACHE_KEY);
    }

    /// Persists the session together with the cookies currently held by the engine.
    pub fn remember_session(&self, session: &Session) {
        self.cache.store(
            SESSION_CACHE_KEY,
            json!({
                "csrf": session.csrf_token,
                "user_key": session.user_key,
                "created_at": session.created_at,
                "cookies": self.engine.export_cookies(),
            }),
        );
    }

    /// Restores the cached session into the engine, or returns `None` when there is none or it
    /// is not valid.
    #[must_use]
    pub fn restore_cached_session(&self) -> Option<Session> {
        let data = self
            .cache
            .fetch(SESSION_CACHE_KEY, |value| Some(value.clone()))?;

        let csrf = data
            .get("csrf")
            .and_then(Value::as_str)
            .filter(|csrf| !csrf.is_empty())?;
        let cookies = data
            .get("cookies")
            .filter(|cookies| cookies.as_object().is_some_and(|map| !map.is_empty()))?;

        if !self.engine.import_cookies(cookies) {
            return None;
        }

        let user_key = data
            .get("user_key")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let created_at = match data.get("created_at") {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
            Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };

        Some(Session::new(csrf, user_key, created_at))
    }

    async fn submit_credentials(
        &self,
        login_page: &TransportResponse,
    ) -> Result<TransportResponse> {
        let Some(form) = find_login_form(&HtmlDocument::parse(&login_page.body)) else {
            return Err(Error::authentication(
                "Ista authentication failed at step \"login page\": login form not found in the response. The authentication flow of mijn.ista.nl may have changed.",
                AuthenticationStep::LoginPage,
                Some(login_page.status),
            ));
        };

        let action = resolve_action(&form, &login_page.url, AuthenticationStep::Credentials)?;

        let mut fields = form.hidden_fields();
        upsert(&mut fields, "username", &self.username);
        upsert(&mut fields, "password", &self.password);

        let response = self
            .request(
                TransportRequest::submit_form(
                    action,
                    "credential submission",
                    fields,
                    &login_page.url,
                    false,
                ),
                AuthenticationStep::Credentials,
            )
            .await?;

        if find_login_form(&HtmlDocument::parse(&response.body)).is_some() {
            return Err(Error::authentication(
                "Ista authentication failed at step \"credential submission\": the login form was returned again. The username or password was probably rejected.",
                AuthenticationStep::Credentials,
                Some(response.status),
            ));
        }

        Ok(response)
    }

    async fn submit_oidc_callback(
        &self,
        callback_page: &TransportResponse,
    ) -> Result<TransportResponse> {
        let form = HtmlDocument::parse(&callback_page.body)
            .forms()
            .into_iter()
            .find(|candidate| !candidate.hidden_fields().is_empty());

        let Some(form) = form else {
            return Err(Error::authentication(
                "Ista authentication failed at step \"credential submission\": OIDC callback form not found in the response. The authentication flow of mijn.ista.nl may have changed.",
                AuthenticationStep::Credentials,
                Some(callback_page.status),
            ));
        };

        let action = resolve_action(&form, &callback_page.url, AuthenticationStep::OidcCallback)?;

        self.request(
            TransportRequest::submit_form(
                action,
                "OIDC callback",
                form.hidden_fields(),
                &callback_page.url,
                true,
            ),
            AuthenticationStep::OidcCallback,
        )
        .await
    }

    fn extract_session(&self, html: &str) -> Result<Session> {
        let document = HtmlDocument::parse(html);

        let Some(csrf) = csrf_token_from(&document) else {
            return Err(Error::authentication(
                "Ista authentication failed at step \"session establishment\": CSRF token not found on the home page. The login probably did not complete or the HTML structure of mijn.ista.nl changed.",
                AuthenticationStep::Session,
                None,
            ));
        };

        if !has_session_marker(&document) {
            return Err(Error::authentication(
                "Ista authentication failed at step \"session establishment\": the home page does not look authenticated (session marker missing).",
                AuthenticationStep::Session,
                None,
            ));
        }

        let user_key = document
            .input_by_id_or_name(USER_KEY_ID)
            .and_then(|input| input.get("value").cloned())
            .unwrap_or_default();

        Ok(Session::new(csrf, user_key, self.engine.now()))
    }

    async fn request(
        &self,
        request: TransportRequest,
        step: AuthenticationStep,
    ) -> Result<TransportResponse> {
        match self.engine.send(request).await {
            Ok(response) => Ok(response),
            Err(error) if error.is_http() => {
                let status = error.status();
                let hint = if status == Some(401) && step == AuthenticationStep::LoginPage {
                    " The server treated the request as a non-browser client."
                } else {
                    ""
                };

                Err(Error::Authentication {
                    message: format!(
                        "Ista authentication failed at step \"{step}\" (HTTP {}).{hint}",
                        status.unwrap_or(0)
                    ),
                    step,
                    status,
                    source: Some(Box::new(error)),
                })
            }
            Err(error) => Err(error),
        }
    }
}

fn upsert(fields: &mut Vec<(String, String)>, name: &str, value: &str) {
    match fields.iter_mut().find(|(existing, _)| existing == name) {
        Some(entry) => value.clone_into(&mut entry.1),
        None => fields.push((name.to_owned(), value.to_owned())),
    }
}

fn find_login_form(document: &HtmlDocument) -> Option<HtmlForm> {
    let mut fallback = None;

    for form in document.forms() {
        if form.id() == Some(KEYCLOAK_FORM_ID) {
            return Some(form);
        }

        if fallback.is_none()
            && form.has_input_named("username")
            && form.has_input_named("password")
        {
            fallback = Some(form);
        }
    }

    fallback
}

fn resolve_action(form: &HtmlForm, page_url: &str, step: AuthenticationStep) -> Result<String> {
    let untrusted = || {
        Error::authentication(
            format!(
                "Ista authentication failed at step \"{step}\": the form posts to an untrusted address. The authentication flow of mijn.ista.nl may have changed."
            ),
            step,
            None,
        )
    };

    let url = match form.action() {
        None => page_url.to_owned(),
        Some(action) => reqwest::Url::parse(page_url)
            .and_then(|base| base.join(action))
            .map_err(|_error| untrusted())?
            .to_string(),
    };

    let parsed = reqwest::Url::parse(&url).map_err(|_error| untrusted())?;
    let trusted = parsed.scheme() == "https"
        && parsed
            .host_str()
            .is_some_and(|host| TRUSTED_HOSTS.contains(&host.to_ascii_lowercase().as_str()));

    if trusted { Ok(url) } else { Err(untrusted()) }
}

fn csrf_token_from(document: &HtmlDocument) -> Option<String> {
    document
        .meta_content("csrf-token")
        .filter(|token| !token.is_empty())
}

fn has_session_marker(document: &HtmlDocument) -> bool {
    document
        .input_by_id_or_name(SESSION_MARKER_ID)
        .is_some_and(|marker| marker.get("value").is_some_and(|value| !value.is_empty()))
}

fn is_authenticated_page(document: &HtmlDocument) -> bool {
    csrf_token_from(document).is_some() && has_session_marker(document)
}
