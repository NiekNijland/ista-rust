use std::fmt;

use serde_json::Value;

use super::Method;

/// What kind of browser request the portal should believe it receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// Top-level GET navigation, as typed or followed by a browser.
    Navigation,
    /// Top-level form POST navigation (Keycloak login, OIDC `form_post` callback).
    FormSubmission,
    /// XHR/fetch call to the JSON API.
    Api,
}

/// A request as the [`HttpEngine`](super::HttpEngine) understands it: what to send, how it is
/// labelled in errors and whether it may be replayed.
#[derive(Clone, PartialEq, Eq)]
pub struct TransportRequest {
    /// HTTP method.
    pub method: Method,
    /// Absolute URL.
    pub url: String,
    /// Human readable label used in errors, for example `login page`.
    pub step: String,
    /// Browser request kind that decides the headers.
    pub kind: RequestKind,
    /// Form fields of a form submission, in order.
    pub form_params: Option<Vec<(String, String)>>,
    /// JSON payload of an API call.
    pub json_payload: Option<Value>,
    /// Page the request originates from; `None` for a typed navigation.
    pub referer: Option<String>,
    /// Whether transport errors and 403/429/5xx may be retried. Disabled for requests that must
    /// not be replayed, such as the credential POST.
    pub retry: bool,
    /// CSRF token echoed in the `X-CSRF-TOKEN-ista-NL_TP` header of API calls.
    pub csrf_token: Option<String>,
}

impl fmt::Debug for TransportRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransportRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("step", &self.step)
            .field("kind", &self.kind)
            .field("retry", &self.retry)
            .finish_non_exhaustive()
    }
}

impl TransportRequest {
    fn base<S: Into<String>, T: Into<String>>(
        method: Method,
        url: S,
        step: T,
        kind: RequestKind,
    ) -> Self {
        Self {
            method,
            url: url.into(),
            step: step.into(),
            kind,
            form_params: None,
            json_payload: None,
            referer: None,
            retry: true,
            csrf_token: None,
        }
    }

    /// A top-level GET navigation.
    #[must_use]
    pub fn navigate<S: Into<String>, T: Into<String>>(
        url: S,
        step: T,
        referer: Option<&str>,
    ) -> Self {
        Self {
            referer: referer.map(str::to_owned),
            ..Self::base(Method::Get, url, step, RequestKind::Navigation)
        }
    }

    /// A top-level form POST.
    #[must_use]
    pub fn submit_form<S: Into<String>, T: Into<String>>(
        url: S,
        step: T,
        form_params: Vec<(String, String)>,
        referer: &str,
        retry: bool,
    ) -> Self {
        Self {
            form_params: Some(form_params),
            referer: Some(referer.to_owned()),
            retry,
            ..Self::base(Method::Post, url, step, RequestKind::FormSubmission)
        }
    }

    /// A JSON API call.
    #[must_use]
    pub fn api<S: Into<String>, T: Into<String>, C: Into<String>>(
        url: S,
        step: T,
        payload: Value,
        csrf_token: C,
    ) -> Self {
        Self {
            json_payload: Some(payload),
            csrf_token: Some(csrf_token.into()),
            ..Self::base(Method::Post, url, step, RequestKind::Api)
        }
    }

    /// A GET on the API without CSRF header, as the portal itself does for the session refresh.
    #[must_use]
    pub fn api_get<S: Into<String>, T: Into<String>>(url: S, step: T) -> Self {
        Self::base(Method::Get, url, step, RequestKind::Api)
    }

    /// An authenticated page GET, sent as a same-origin navigation.
    #[must_use]
    pub fn page<S: Into<String>, T: Into<String>>(url: S, step: T, referer: &str) -> Self {
        Self::navigate(url, step, Some(referer))
    }

    /// Follows a redirect: 301/302/303 turn a POST into a body-less GET navigation, 307/308
    /// (and any redirect of a GET) replay the request.
    #[must_use]
    pub fn redirected_to<S: Into<String>>(&self, url: S, status: u16) -> Self {
        let replay = matches!(status, 307 | 308) || self.method == Method::Get;

        if replay {
            return Self {
                url: url.into(),
                ..self.clone()
            };
        }

        Self {
            referer: self.referer.clone(),
            retry: self.retry,
            ..Self::base(Method::Get, url, self.step.clone(), RequestKind::Navigation)
        }
    }

    /// Whether the request carries a body.
    #[must_use]
    pub fn has_body(&self) -> bool {
        self.form_params.is_some() || self.json_payload.is_some()
    }
}

/// A successful response of the engine, with the final URL after redirects. Its `Debug` output
/// hides the body, which can hold the CSRF token.
#[derive(Clone, PartialEq, Eq)]
pub struct TransportResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response body.
    pub body: String,
    /// URL of the request that produced the response, after following redirects.
    pub url: String,
}

impl fmt::Debug for TransportResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransportResponse")
            .field("status", &self.status)
            .field("url", &self.url)
            .field("body_len", &self.body.len())
            .finish()
    }
}
