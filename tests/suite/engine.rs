//! The shared transport: redirects, retries, Retry-After, cookies, delays and stats.

use std::collections::BTreeMap;
use std::sync::Arc;

use ista::Error;
use ista::support::{
    EngineSettings, HttpEngine, HttpResponse, Method, RequestKind, TransportError, TransportRequest,
};
use ista::testing::{FakeClock, FakeTransport};
use serde_json::json;

fn engine(
    transport: &Arc<FakeTransport>,
    clock: &Arc<FakeClock>,
    settings: EngineSettings,
) -> HttpEngine {
    HttpEngine::new(
        Arc::<FakeTransport>::clone(transport),
        Arc::<FakeClock>::clone(clock),
        settings,
    )
}

fn retrying(max_retries: u32) -> EngineSettings {
    EngineSettings {
        max_retries,
        ..EngineSettings::default()
    }
}

fn get(url: &str) -> TransportRequest {
    TransportRequest::navigate(url, "test page", None)
}

fn redirect(status: u16, location: &str) -> HttpResponse {
    HttpResponse::new(status, "").with_header("Location", location)
}

fn setup(
    responses: Vec<HttpResponse>,
    settings: EngineSettings,
) -> (Arc<FakeTransport>, Arc<FakeClock>, HttpEngine) {
    let transport = Arc::new(FakeTransport::new().with_responses(responses));
    let clock = Arc::new(FakeClock::new());
    let engine = engine(&transport, &clock, settings);

    (transport, clock, engine)
}

#[tokio::test]
async fn a_redirect_without_location_is_an_error() {
    let (_, _, engine) = setup(vec![HttpResponse::new(302, "")], EngineSettings::default());

    let error = engine.send(get("https://a.example/x")).await.unwrap_err();

    assert_eq!(
        error.message(),
        "Ista test page request was redirected (HTTP 302) without a Location header."
    );
    assert_eq!(engine.stats().failures, 1);
}

#[tokio::test]
async fn at_most_five_redirects_are_followed() {
    let responses = (0..6).map(|i| redirect(302, &format!("/r{i}"))).collect();
    let (transport, _, engine) = setup(responses, EngineSettings::default());

    let error = engine.send(get("https://a.example/x")).await.unwrap_err();

    assert_eq!(
        error.message(),
        "Ista test page request exceeded the redirect limit of 5."
    );
    assert_eq!(transport.requests().len(), 6);
}

#[tokio::test]
async fn redirects_resolve_relative_locations_and_return_the_final_url() {
    let (transport, _, engine) = setup(
        vec![
            redirect(301, "/b/c"),
            redirect(302, "https://other.example/d"),
            HttpResponse::new(200, "done"),
        ],
        EngineSettings::default(),
    );

    let response = engine.send(get("https://a.example/x/y")).await.unwrap();

    assert_eq!(response.body, "done");
    assert_eq!(response.url, "https://other.example/d");
    assert_eq!(transport.requests()[1].url, "https://a.example/b/c");
    assert_eq!(engine.stats().successes, 1);
    assert_eq!(engine.stats().requests, 3);
}

#[tokio::test]
async fn a_307_replays_the_post_body_and_a_302_turns_it_into_a_get() {
    let (transport, _, engine) = setup(
        vec![
            redirect(307, "/again"),
            redirect(302, "/final"),
            HttpResponse::new(200, ""),
        ],
        EngineSettings::default(),
    );
    let request = TransportRequest::submit_form(
        "https://a.example/post",
        "form",
        vec![
            ("a".to_owned(), "b c".to_owned()),
            ("d".to_owned(), "&=".to_owned()),
        ],
        "https://a.example/page",
        true,
    );

    engine.send(request).await.unwrap();
    let requests = transport.requests();

    assert_eq!(requests[1].method, Method::Post);
    assert_eq!(requests[1].body.as_deref(), Some("a=b+c&d=%26%3D"));
    assert_eq!(
        requests[1].form_fields(),
        vec![
            ("a".to_owned(), "b c".to_owned()),
            ("d".to_owned(), "&=".to_owned())
        ]
    );
    assert_eq!(requests[2].method, Method::Get);
    assert_eq!(requests[2].body, None);
    assert_eq!(requests[2].header("Content-Type"), None);
}

#[tokio::test]
async fn status_codes_map_to_error_variants() {
    for (status, expected) in [
        (404, "NotFound"),
        (410, "Gone"),
        (418, "Http"),
        (304, "Http"),
    ] {
        let (_, _, engine) = setup(
            vec![HttpResponse::new(status, "body")],
            EngineSettings::default(),
        );

        let error = engine.send(get("https://a.example/")).await.unwrap_err();
        let name = match &error {
            Error::NotFound { .. } => "NotFound",
            Error::Gone { .. } => "Gone",
            Error::Http { .. } => "Http",
            other => panic!("unexpected error {other:?}"),
        };

        assert_eq!(name, expected);
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.step(), Some("test page"));
        assert!(!error.message().contains("body"));
        assert_eq!(engine.stats().content_failures, 1);
    }
}

#[tokio::test]
async fn server_errors_count_as_failures() {
    let (_, _, engine) = setup(vec![HttpResponse::new(502, "")], EngineSettings::default());

    engine.send(get("https://a.example/")).await.unwrap_err();

    assert_eq!(engine.stats().failures, 1);
    assert_eq!(engine.stats().content_failures, 0);
}

#[tokio::test]
async fn retries_use_exponential_backoff_within_the_jitter_window() {
    let (transport, clock, engine) = setup(
        vec![
            HttpResponse::new(500, ""),
            HttpResponse::new(500, ""),
            HttpResponse::new(200, ""),
        ],
        EngineSettings {
            max_retries: 2,
            retry_delay_milliseconds: 1000,
            ..EngineSettings::default()
        },
    );

    engine.send(get("https://a.example/")).await.unwrap();

    let sleeps = clock.sleep_calls();
    assert_eq!(sleeps.len(), 2);
    assert!((750..=1250).contains(&sleeps[0]));
    assert!((1500..=2500).contains(&sleeps[1]));
    assert_eq!(transport.requests().len(), 3);
    assert_eq!(engine.stats().retries, 2);
}

#[tokio::test]
async fn retry_after_seconds_and_dates_win_over_a_smaller_backoff() {
    let (_, clock, engine) = setup(
        vec![
            HttpResponse::new(429, "").with_header("Retry-After", "7"),
            HttpResponse::new(503, "").with_header("Retry-After", "Thu, 01 Jan 1970 00:00:20 GMT"),
            HttpResponse::new(429, "").with_header("Retry-After", "600"),
            HttpResponse::new(429, "").with_header("Retry-After", "soon"),
            HttpResponse::new(200, ""),
        ],
        retrying(4),
    );

    engine.send(get("https://a.example/")).await.unwrap();

    assert_eq!(clock.sleep_calls(), [7000, 13_000, 60_000]);
}

#[tokio::test]
async fn retry_after_is_only_read_for_429_and_503() {
    let (_, clock, engine) = setup(
        vec![
            HttpResponse::new(500, "").with_header("Retry-After", "30"),
            HttpResponse::new(200, ""),
        ],
        retrying(1),
    );

    engine.send(get("https://a.example/")).await.unwrap();

    assert_eq!(clock.sleep_calls().len(), 0);
}

#[tokio::test]
async fn a_403_clears_the_cookies_before_the_retry() {
    let (transport, _, engine) = setup(
        vec![
            HttpResponse::new(200, "").with_header("Set-Cookie", "sid=1; Path=/"),
            HttpResponse::new(403, ""),
            HttpResponse::new(200, ""),
        ],
        retrying(1),
    );

    engine.send(get("https://a.example/")).await.unwrap();
    engine.send(get("https://a.example/")).await.unwrap();
    let requests = transport.requests();

    assert_eq!(requests[1].header("Cookie"), Some("sid=1"));
    assert_eq!(requests[2].header("Cookie"), None);
    assert_eq!(engine.stats().session_resets, 1);
}

#[tokio::test]
async fn transport_errors_are_retried_and_then_reported_without_query_strings() {
    let transport = Arc::new(FakeTransport::new());
    transport.push(Err(TransportError::new(
        "down https://a.example/x?token=SECRET",
    )));
    transport.push(Err(TransportError::new(
        "down https://a.example/x?token=SECRET",
    )));
    let clock = Arc::new(FakeClock::new());
    let engine = engine(&transport, &clock, retrying(1));

    let error = engine.send(get("https://a.example/x")).await.unwrap_err();

    assert_eq!(
        error.message(),
        "Ista test page request failed: down https://a.example/x"
    );
    assert_eq!(engine.stats().retries, 1);
    assert_eq!(engine.stats().failures, 1);
}

#[tokio::test]
async fn non_retryable_requests_fail_on_the_first_error() {
    let (transport, _, engine) = setup(vec![HttpResponse::new(500, "")], retrying(3));
    let mut request = get("https://a.example/");
    request.retry = false;

    engine.send(request).await.unwrap_err();

    assert_eq!(transport.requests().len(), 1);
}

#[tokio::test]
async fn the_request_delay_applies_between_operations_only() {
    let (_, clock, engine) = setup(
        vec![
            HttpResponse::new(200, ""),
            HttpResponse::new(200, ""),
            HttpResponse::new(200, ""),
        ],
        EngineSettings {
            request_delay_milliseconds: 100,
            request_delay_jitter_milliseconds: 50,
            ..EngineSettings::default()
        },
    );

    for _ in 0..3 {
        engine.send(get("https://a.example/")).await.unwrap();
    }

    let sleeps = clock.sleep_calls();
    assert_eq!(sleeps.len(), 2);
    assert!(sleeps.iter().all(|sleep| (100..=150).contains(sleep)));
    assert!(engine.stats().total_sleep_ms >= 200.0);
}

#[tokio::test]
async fn the_request_window_blocks_until_the_stats_are_reset() {
    let (_, _, engine) = setup(
        vec![HttpResponse::new(200, ""), HttpResponse::new(200, "")],
        EngineSettings {
            max_requests_per_window: 1,
            ..EngineSettings::default()
        },
    );

    engine.send(get("https://a.example/")).await.unwrap();
    let blocked = engine.send(get("https://a.example/")).await.unwrap_err();
    engine.reset_stats();
    engine.send(get("https://a.example/")).await.unwrap();

    assert!(matches!(blocked, Error::RequestLimit { .. }));
}

#[tokio::test]
async fn default_headers_override_browser_headers_case_insensitively() {
    let headers = BTreeMap::from([
        ("user-agent".to_owned(), "custom-agent".to_owned()),
        ("X-Extra".to_owned(), "1".to_owned()),
    ]);
    let (transport, _, engine) = setup(
        vec![HttpResponse::new(200, "")],
        EngineSettings {
            default_headers: headers,
            ..EngineSettings::default()
        },
    );

    engine.send(get("https://a.example/")).await.unwrap();
    let request = &transport.requests()[0];

    assert_eq!(request.header("User-Agent"), Some("custom-agent"));
    assert_eq!(request.header("X-Extra"), Some("1"));
    assert_eq!(
        request
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
            .count(),
        1
    );
}

#[tokio::test]
async fn api_requests_send_json_bodies() {
    let (transport, _, engine) = setup(
        vec![HttpResponse::new(200, "{}")],
        EngineSettings::default(),
    );

    engine
        .send(TransportRequest::api(
            "https://mijn.ista.nl/api/x",
            "X",
            json!({"a": 1}),
            "tok",
        ))
        .await
        .unwrap();
    let request = &transport.requests()[0];

    assert_eq!(request.body.as_deref(), Some(r#"{"a":1}"#));
    assert_eq!(request.header("X-CSRF-TOKEN-ista-NL_TP"), Some("tok"));
    assert_eq!(request.json_body(), Some(json!({"a": 1})));
}

#[tokio::test]
async fn cookies_can_be_exported_and_imported() {
    let (_, _, source) = setup(
        vec![HttpResponse::new(200, "").with_header("Set-Cookie", "sid=1; Path=/")],
        EngineSettings::default(),
    );
    source.send(get("https://a.example/")).await.unwrap();
    let exported = source.export_cookies();
    let (transport, _, target) = setup(vec![HttpResponse::new(200, "")], EngineSettings::default());

    assert!(target.import_cookies(&exported));
    assert!(!target.import_cookies(&json!("nope")));
    target.send(get("https://a.example/")).await.unwrap();

    assert_eq!(transport.requests()[0].header("Cookie"), Some("sid=1"));
}

#[tokio::test]
async fn record_retry_and_now_and_sleep_are_exposed() {
    let (_, clock, engine) = setup(vec![], EngineSettings::default());
    clock.set_now(10.0);

    engine.record_retry();
    engine.sleep_milliseconds(0).await;
    engine.sleep_milliseconds(250).await;

    assert_eq!(engine.stats().retries, 1);
    assert!((engine.now() - 10.25).abs() < 1e-9);
    assert!((engine.stats().total_sleep_ms - 250.0).abs() < f64::EPSILON);
    assert_eq!(clock.sleep_calls(), [250]);
}

#[tokio::test]
async fn stats_track_the_last_request() {
    let (_, clock, engine) = setup(vec![HttpResponse::new(200, "")], EngineSettings::default());
    clock.set_now(5.0);

    engine.send(get("https://a.example/")).await.unwrap();

    assert_eq!(engine.stats().last_request_at, Some(5.0));
}

#[test]
fn request_constructors_set_kind_and_body() {
    let api_get = TransportRequest::api_get("https://a.example/", "x");
    let page = TransportRequest::page("https://a.example/", "x", "https://a.example/Home");

    assert_eq!(api_get.kind, RequestKind::Api);
    assert!(!api_get.has_body());
    assert_eq!(page.kind, RequestKind::Navigation);
    assert_eq!(page.referer.as_deref(), Some("https://a.example/Home"));
    assert!(format!("{page:?}").contains("TransportRequest"));
}
