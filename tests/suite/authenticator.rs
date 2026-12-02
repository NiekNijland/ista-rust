//! Login flow tests: the canned chain is shaped like the live flow of 2026-12-02.

use std::error::Error as _;
use std::sync::Arc;

use crate::common::{
    AUTH_URL, PASSWORD, USERNAME, callback_page, entry_redirect, fixture, guarded, home_page,
    login_page, ok, status, successful_login, transport,
};
use ista::Error;
use ista::support::{
    AuthenticationStep, Authenticator, Cache, CacheStore, EngineSettings, HttpEngine, HttpResponse,
    MemoryCache,
};
use ista::testing::{FakeClock, FakeTransport};
use serde_json::json;

fn engine(transport: &Arc<FakeTransport>, settings: EngineSettings) -> Arc<HttpEngine> {
    Arc::new(HttpEngine::new(
        Arc::<FakeTransport>::clone(transport),
        Arc::new(FakeClock::new()),
        settings,
    ))
}

fn authenticator_with(
    transport: &Arc<FakeTransport>,
    cache: Option<&Arc<MemoryCache>>,
    settings: EngineSettings,
) -> Authenticator {
    let cache = cache.map(|cache| -> Arc<dyn Cache> { Arc::<MemoryCache>::clone(cache) });

    Authenticator::new(
        engine(transport, settings),
        CacheStore::new(cache, 3600),
        USERNAME,
        PASSWORD,
    )
}

fn authenticator(transport: &Arc<FakeTransport>) -> Authenticator {
    authenticator_with(transport, None, EngineSettings::default())
}

fn form_of(request: &ista::support::HttpRequest) -> Vec<(String, String)> {
    request.form_fields()
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[tokio::test]
async fn successful_login_extracts_the_session() {
    let session = authenticator(&transport(successful_login()))
        .authenticate()
        .await
        .unwrap();

    assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
    assert_eq!(session.user_key, "USER-KEY-PLACEHOLDER");
}

#[tokio::test]
async fn login_starts_at_home_login_and_follows_the_redirect_chain() {
    let transport = transport(successful_login());
    authenticator(&transport).authenticate().await.unwrap();
    let requests = transport.requests();

    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].method.as_str(), "GET");
    assert_eq!(requests[0].url, "https://mijn.ista.nl/home/login");
    assert_eq!(requests[1].method.as_str(), "GET");
    assert_eq!(requests[1].url, AUTH_URL);
    assert_eq!(requests[2].method.as_str(), "POST");
    assert_eq!(requests[3].method.as_str(), "POST");
    assert_eq!(requests[3].url, "https://mijn.ista.nl/signin-oidc");
}

#[tokio::test]
async fn every_request_of_the_flow_carries_navigation_headers() {
    let transport = transport(successful_login());
    authenticator(&transport).authenticate().await.unwrap();
    let requests = transport.requests();

    for request in &requests {
        assert_eq!(request.header("Sec-Fetch-Mode"), Some("navigate"));
        assert_eq!(request.header("Sec-Fetch-Dest"), Some("document"));
        assert_eq!(request.header("Sec-Fetch-User"), Some("?1"));
        assert_eq!(request.header("Upgrade-Insecure-Requests"), Some("1"));
        assert!(request.header("Accept").unwrap().contains("text/html"));
        assert!(request.header("Accept-Language").unwrap().contains("nl-NL"));
        assert!(
            request
                .header("User-Agent")
                .unwrap()
                .contains("Mozilla/5.0")
        );
    }

    assert_eq!(requests[0].header("Sec-Fetch-Site"), Some("none"));
    assert_eq!(requests[2].header("Sec-Fetch-Site"), Some("same-origin"));
    assert_eq!(requests[3].header("Sec-Fetch-Site"), Some("cross-site"));
    assert_eq!(requests[3].header("Origin"), Some("https://login.ista.com"));
}

#[tokio::test]
async fn server_that_rejects_requests_without_navigation_headers_still_logs_in() {
    let transport = Arc::new(FakeTransport::new());
    for response in successful_login() {
        transport.push_responder(guarded(response));
    }

    let session = authenticator(&transport).authenticate().await.unwrap();

    assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
}

#[tokio::test]
async fn entry_point_401_names_the_step_and_status() {
    let error = authenticator(&transport(vec![status(401)]))
        .authenticate()
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::Authentication {
            step: AuthenticationStep::LoginPage,
            status: Some(401),
            ..
        }
    ));
    assert!(error.message().contains("step \"login page\""));
    assert!(error.message().contains("HTTP 401"));
    assert!(error.message().contains("non-browser client"));
    assert_eq!(
        error.source().map(ToString::to_string).as_deref(),
        Some("Ista login page request failed with HTTP 401.")
    );
}

#[tokio::test]
async fn credentials_are_posted_to_the_decoded_form_action_with_hidden_fields() {
    let transport = transport(successful_login());
    authenticator(&transport).authenticate().await.unwrap();
    let request = &transport.requests()[2];
    let form = form_of(request);

    assert_eq!(
        request.url,
        "https://login.ista.com/realms/portal_nl/login-actions/authenticate?session_code=SESSION-CODE-PLACEHOLDER&execution=EXECUTION-PLACEHOLDER&client_id=mijnista&tab_id=TAB-ID-PLACEHOLDER&client_data=CLIENT-DATA-PLACEHOLDER"
    );
    assert_eq!(
        request.header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(field(&form, "username"), Some(USERNAME));
    assert_eq!(field(&form, "password"), Some(PASSWORD));
    assert!(field(&form, "credentialId").is_some());
    assert!(field(&form, "demoCheckbox").is_none());
}

#[tokio::test]
async fn oidc_callback_posts_the_form_post_fields() {
    let transport = transport(successful_login());
    authenticator(&transport).authenticate().await.unwrap();
    let form = form_of(&transport.requests()[3]);
    let names: Vec<&str> = form.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(names, ["code", "iss", "state", "session_state"]);
    assert_eq!(
        field(&form, "iss"),
        Some("https://login.ista.com/realms/portal_nl")
    );
}

#[tokio::test]
async fn callback_fields_are_extracted_regardless_of_attribute_order_and_quoting() {
    let transport = transport(vec![
        entry_redirect(),
        login_page(),
        ok(fixture("oidc-callback-reordered.html")),
        home_page(),
    ]);
    authenticator(&transport).authenticate().await.unwrap();

    assert_eq!(
        form_of(&transport.requests()[3]),
        vec![
            ("code".to_owned(), "AUTH-CODE-PLACEHOLDER".to_owned()),
            ("state".to_owned(), "STATE & PLACEHOLDER".to_owned()),
        ]
    );
}

#[tokio::test]
async fn cookies_stay_on_their_own_host() {
    let transport = transport(successful_login());
    authenticator(&transport).authenticate().await.unwrap();
    let requests = transport.requests();

    assert_eq!(requests[0].header("Cookie"), None);
    assert_eq!(requests[1].header("Cookie"), None);
    assert_eq!(
        requests[2].header("Cookie"),
        Some("AUTH_SESSION_ID=PLACEHOLDER; KC_RESTART=PLACEHOLDER")
    );
    let callback_cookie = requests[3].header("Cookie").unwrap();
    assert!(callback_cookie.contains(".AspNetCore.Correlation.PLACEHOLDER=PLACEHOLDER"));
    assert!(!callback_cookie.contains("AUTH_SESSION_ID"));
}

#[tokio::test]
async fn redirect_after_the_callback_post_is_followed_as_get() {
    let transport = transport(vec![
        entry_redirect(),
        login_page(),
        callback_page(),
        HttpResponse::new(302, "")
            .with_header("Location", "/home/index")
            .with_header(
                "Set-Cookie",
                ".AspNetCore.Cookies=PLACEHOLDER; path=/; secure",
            ),
        home_page(),
    ]);

    let session = authenticator(&transport).authenticate().await.unwrap();
    let requests = transport.requests();

    assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[4].method.as_str(), "GET");
    assert_eq!(requests[4].url, "https://mijn.ista.nl/home/index");
    assert_eq!(requests[4].body, None);
    assert!(
        requests[4]
            .header("Cookie")
            .unwrap()
            .contains(".AspNetCore.Cookies=PLACEHOLDER")
    );
}

#[tokio::test]
async fn an_authenticated_callback_page_skips_the_oidc_post() {
    let transport = transport(vec![entry_redirect(), login_page(), home_page()]);

    let session = authenticator(&transport).authenticate().await.unwrap();

    assert_eq!(session.user_key, "USER-KEY-PLACEHOLDER");
    assert_eq!(transport.requests().len(), 3);
}

#[tokio::test]
async fn missing_login_form_is_an_authentication_error() {
    let error = authenticator(&transport(vec![ok(
        "<html><body><h1>No form here</h1></body></html>",
    )]))
    .authenticate()
    .await
    .unwrap_err();

    assert!(error.message().contains("login form not found"));
}

#[tokio::test]
async fn a_form_with_username_and_password_inputs_is_used_as_fallback() {
    let page = r#"<form action="/login-actions/x" method="post"><input name="username"><input name="password"></form>"#
        .replace("/login-actions/x", "https://login.ista.com/x");
    let transport = transport(vec![ok(page), callback_page(), home_page()]);

    authenticator(&transport).authenticate().await.unwrap();

    assert_eq!(transport.requests()[1].url, "https://login.ista.com/x");
}

#[tokio::test]
async fn rejected_credentials_are_reported_without_echoing_them() {
    let error = authenticator(&transport(vec![
        entry_redirect(),
        login_page(),
        login_page(),
    ]))
    .authenticate()
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        Error::Authentication {
            step: AuthenticationStep::Credentials,
            ..
        }
    ));
    assert!(error.message().contains("login form was returned again"));
    assert!(!error.message().contains(USERNAME));
    assert!(!error.message().contains(PASSWORD));
}

#[tokio::test]
async fn credential_post_is_never_replayed() {
    let transport = transport(vec![entry_redirect(), login_page(), status(500)]);
    let settings = EngineSettings {
        max_retries: 3,
        ..EngineSettings::default()
    };

    let error = authenticator_with(&transport, None, settings)
        .authenticate()
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::Authentication {
            step: AuthenticationStep::Credentials,
            status: Some(500),
            ..
        }
    ));
    assert!(
        error
            .message()
            .contains("step \"credential submission\" (HTTP 500)")
    );
    assert_eq!(transport.requests().len(), 3);
}

#[tokio::test]
async fn form_posting_to_an_untrusted_host_is_refused() {
    let evil = fixture("keycloak-login-form.html")
        .replace("https://login.ista.com/", "https://evil.example.invalid/");
    let transport = transport(vec![entry_redirect(), ok(evil)]);

    let error = authenticator(&transport).authenticate().await.unwrap_err();

    assert!(error.message().contains("untrusted address"));
    assert_eq!(transport.requests().len(), 2);
}

#[tokio::test]
async fn form_posting_over_plain_http_is_refused() {
    let insecure = fixture("keycloak-login-form.html")
        .replace("https://login.ista.com/", "http://login.ista.com/");

    let error = authenticator(&transport(vec![entry_redirect(), ok(insecure)]))
        .authenticate()
        .await
        .unwrap_err();

    assert!(error.message().contains("untrusted address"));
}

#[tokio::test]
async fn missing_oidc_callback_form_is_an_authentication_error() {
    let error = authenticator(&transport(vec![
        entry_redirect(),
        login_page(),
        ok("<html><body>No OIDC fields</body></html>"),
    ]))
    .authenticate()
    .await
    .unwrap_err();

    assert!(error.message().contains("OIDC callback form not found"));
}

#[tokio::test]
async fn missing_csrf_token_is_an_authentication_error() {
    let error = authenticator(&transport(vec![
        entry_redirect(),
        login_page(),
        callback_page(),
        ok("<html><body><h1>No session here</h1></body></html>"),
    ]))
    .authenticate()
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        Error::Authentication {
            step: AuthenticationStep::Session,
            ..
        }
    ));
    assert!(error.message().contains("CSRF token not found"));
}

#[tokio::test]
async fn missing_session_marker_is_an_authentication_error() {
    let error = authenticator(&transport(vec![
        entry_redirect(),
        login_page(),
        callback_page(),
        ok(r#"<html><head><meta name="csrf-token" content="X"></head><body><input id="__twj_" value=""></body></html>"#),
    ]))
    .authenticate()
    .await
    .unwrap_err();

    assert!(error.message().contains("session marker missing"));
}

#[tokio::test]
async fn csrf_token_is_found_regardless_of_attribute_order() {
    let session = authenticator(&transport(vec![
        entry_redirect(),
        login_page(),
        callback_page(),
        ok(r#"<html><head><META CONTENT="reordered-csrf" NAME="csrf-token"></head><body><input value="1" type="hidden" ID="__twj_"></body></html>"#),
    ]))
    .authenticate()
    .await
    .unwrap();

    assert_eq!(session.csrf_token, "reordered-csrf");
    assert_eq!(session.user_key, "");
}

#[tokio::test]
async fn network_error_names_the_step_and_does_not_leak_the_query_string() {
    let transport = Arc::new(FakeTransport::new().with_error(
        "error sending request for url (https://mijn.ista.nl/home/login?session_code=SECRET-SESSION)",
    ));

    let error = authenticator(&transport).authenticate().await.unwrap_err();

    assert!(matches!(&error, Error::Transport { step, .. } if step == "login page"));
    assert!(error.message().contains("Ista login page request failed"));
    assert!(!error.message().contains("SECRET-SESSION"));
}

#[tokio::test]
async fn network_error_on_credential_post_has_no_cause() {
    let transport = Arc::new(
        FakeTransport::new()
            .with_response(entry_redirect())
            .with_response(login_page())
            .with_error("Connection refused"),
    );

    let error = authenticator(&transport).authenticate().await.unwrap_err();

    assert!(matches!(&error, Error::Transport { step, .. } if step == "credential submission"));
    assert!(error.source().is_none());
}

#[tokio::test]
async fn cached_session_avoids_reauthentication_and_restores_cookies() {
    let cache = Arc::new(MemoryCache::new());
    let first = authenticator_with(
        &transport(successful_login()),
        Some(&cache),
        EngineSettings::default(),
    )
    .authenticate()
    .await
    .unwrap();

    let second_transport = Arc::new(FakeTransport::new());
    let second = authenticator_with(&second_transport, Some(&cache), EngineSettings::default())
        .authenticate()
        .await
        .unwrap();

    assert_eq!(second.csrf_token, first.csrf_token);
    assert_eq!(second_transport.requests().len(), 0);
}

#[tokio::test]
async fn corrupt_cached_session_is_ignored() {
    let cache = Arc::new(MemoryCache::new());
    cache.set(
        "ista:session",
        json!({"csrf": "x", "cookies": {"mijn.ista.nl": {"a": "not-an-object"}}}),
        60,
    );

    let session = authenticator_with(
        &transport(successful_login()),
        Some(&cache),
        EngineSettings::default(),
    )
    .authenticate()
    .await
    .unwrap();

    assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
}

#[tokio::test]
async fn incomplete_cached_sessions_are_ignored() {
    let valid_cookies = json!({"mijn.ista.nl": {"a": {"value": "b", "path": "/"}}});

    for entry in [
        json!({"csrf": "", "cookies": valid_cookies}),
        json!({"cookies": valid_cookies}),
        json!({"csrf": "x", "cookies": {}}),
        json!({"csrf": "x"}),
        json!(["not", "an", "object"]),
    ] {
        let cache = Arc::new(MemoryCache::new());
        cache.set("ista:session", entry, 60);

        let session = authenticator_with(
            &transport(successful_login()),
            Some(&cache),
            EngineSettings::default(),
        )
        .authenticate()
        .await
        .unwrap();

        assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
    }
}

#[tokio::test]
async fn cached_session_keeps_user_key_and_creation_time() {
    let cache = Arc::new(MemoryCache::new());
    cache.set(
        "ista:session",
        json!({
            "csrf": "tok",
            "user_key": "key",
            "created_at": 42.5,
            "cookies": {"mijn.ista.nl": {"a": {"value": "b", "path": "/"}}},
        }),
        60,
    );

    let session = authenticator_with(
        &Arc::new(FakeTransport::new()),
        Some(&cache),
        EngineSettings::default(),
    )
    .authenticate()
    .await
    .unwrap();

    assert_eq!(session.user_key, "key");
    assert!((session.created_at - 42.5).abs() < f64::EPSILON);
}

#[tokio::test]
async fn login_ignores_the_cache_and_overwrites_it() {
    let cache = Arc::new(MemoryCache::new());
    cache.set(
        "ista:session",
        json!({"csrf": "stale", "cookies": {"mijn.ista.nl": {"a": {"value": "b", "path": "/"}}}}),
        60,
    );

    let session = authenticator_with(
        &transport(successful_login()),
        Some(&cache),
        EngineSettings::default(),
    )
    .login()
    .await
    .unwrap();

    assert_eq!(session.csrf_token, "CSRF-TOKEN-PLACEHOLDER");
    assert_eq!(
        cache.get("ista:session").unwrap()["csrf"],
        "CSRF-TOKEN-PLACEHOLDER"
    );
}

#[tokio::test]
async fn forget_cached_session_removes_the_cache_entry() {
    let cache = Arc::new(MemoryCache::new());
    cache.set("ista:session", json!({"csrf": "stale"}), 60);

    authenticator_with(
        &Arc::new(FakeTransport::new()),
        Some(&cache),
        EngineSettings::default(),
    )
    .forget_cached_session();

    assert!(cache.get("ista:session").is_none());
}

#[test]
fn authentication_steps_have_stable_labels() {
    assert_eq!(AuthenticationStep::LoginPage.to_string(), "login page");
    assert_eq!(
        AuthenticationStep::Credentials.as_str(),
        "credential submission"
    );
    assert_eq!(AuthenticationStep::OidcCallback.as_str(), "OIDC callback");
    assert_eq!(
        AuthenticationStep::Session.as_str(),
        "session establishment"
    );
}
