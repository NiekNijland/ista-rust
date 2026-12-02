//! Shared helpers for the integration test crates.

use std::sync::Arc;

use ista::support::{HttpRequest, HttpResponse, MemoryCache, TransportError};
use ista::testing::{FakeClock, FakeTransport};
use ista::{Config, Ista};

pub(crate) const USERNAME: &str = "jan@example.invalid";
pub(crate) const PASSWORD: &str = "password-under-test";
pub(crate) const CSRF: &str = "CSRF-TOKEN-PLACEHOLDER";
pub(crate) const AUTH_URL: &str = "https://login.ista.com/realms/portal_nl/protocol/openid-connect/auth?client_id=mijnista&redirect_uri=https%3A%2F%2Fmijn.ista.nl%2Fsignin-oidc&response_type=code&scope=openid%20profile&code_challenge=CHALLENGE-PLACEHOLDER&code_challenge_method=S256&response_mode=form_post&nonce=NONCE-PLACEHOLDER&state=STATE-PLACEHOLDER";

pub(crate) fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));

    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("fixture {path} must exist: {e}"))
}

pub(crate) fn ok(body: impl Into<String>) -> HttpResponse {
    HttpResponse::new(200, body)
}

pub(crate) fn status(code: u16) -> HttpResponse {
    HttpResponse::new(code, "")
}

pub(crate) fn transport(responses: Vec<HttpResponse>) -> Arc<FakeTransport> {
    Arc::new(FakeTransport::new().with_responses(responses))
}

pub(crate) fn user_values() -> HttpResponse {
    ok(fixture("user-values.json")).with_header("Content-Type", "application/json")
}

pub(crate) fn entry_redirect() -> HttpResponse {
    HttpResponse::new(302, "")
        .with_header("Location", AUTH_URL)
        .with_header(
            "Set-Cookie",
            ".AspNetCore.Correlation.PLACEHOLDER=PLACEHOLDER; path=/signin-oidc; secure; samesite=none; httponly",
        )
}

pub(crate) fn login_page() -> HttpResponse {
    ok(fixture("keycloak-login-form.html"))
        .with_header(
            "Set-Cookie",
            "AUTH_SESSION_ID=PLACEHOLDER; Path=/realms/portal_nl/; Secure; HttpOnly",
        )
        .with_header(
            "Set-Cookie",
            "KC_RESTART=PLACEHOLDER; Path=/realms/portal_nl/; Secure; HttpOnly",
        )
}

pub(crate) fn callback_page() -> HttpResponse {
    ok(fixture("oidc-callback.html"))
}

pub(crate) fn home_page() -> HttpResponse {
    ok(fixture("login-response.html")).with_header(
        "Set-Cookie",
        ".AspNetCore.Cookies=PLACEHOLDER; path=/; secure; httponly",
    )
}

pub(crate) fn successful_login() -> Vec<HttpResponse> {
    vec![entry_redirect(), login_page(), callback_page(), home_page()]
}

pub(crate) fn queued(mut first: Vec<HttpResponse>, rest: Vec<HttpResponse>) -> Vec<HttpResponse> {
    first.extend(rest);
    first
}

pub(crate) fn guarded(
    response: HttpResponse,
) -> impl Fn(&HttpRequest) -> Result<HttpResponse, TransportError> + Send + Sync + 'static {
    move |request| {
        if request.header("Sec-Fetch-Mode") == Some("navigate") {
            Ok(response.clone())
        } else {
            Ok(HttpResponse::new(401, ""))
        }
    }
}

pub(crate) fn ista(transport: &Arc<FakeTransport>) -> Ista {
    build(
        transport,
        Config::new().with_retry_delay_milliseconds(0),
        None,
        None,
    )
}

pub(crate) fn build(
    transport: &Arc<FakeTransport>,
    config: Config,
    clock: Option<&Arc<FakeClock>>,
    cache: Option<&Arc<MemoryCache>>,
) -> Ista {
    let mut builder = Ista::builder(USERNAME, PASSWORD)
        .config(config)
        .transport(Arc::<FakeTransport>::clone(transport))
        .clock(clock.map_or_else(|| Arc::new(FakeClock::new()), Arc::<FakeClock>::clone));

    if let Some(cache) = cache {
        builder = builder.cache(Arc::<MemoryCache>::clone(cache));
    }

    builder.build().expect("client builds")
}
