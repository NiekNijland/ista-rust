//! Session handling, resilience and the portal specific behaviour of the client.

use std::sync::Arc;

use ista::IstaClient;
use ista::support::{BrowserHeaders, Cache, HttpResponse, MemoryCache, TransportError};
use ista::testing::{FakeClock, FakeTransport};
use ista::{AuthenticationStep, Config, Error};
use serde_json::json;
use time::macros::date;

use crate::common::{
    AUTH_URL, CSRF, build, fixture, login_page, ok, queued, status, successful_login, transport,
    user_values,
};

fn month_values(has_months: Option<i64>) -> HttpResponse {
    let mut data: serde_json::Value = serde_json::from_str(&fixture("month-values.json")).unwrap();

    if let Some(has_months) = has_months {
        data["hs"] = json!(has_months);
    }

    ok(data.to_string())
}

fn not_ready(retry_after: Option<&str>) -> HttpResponse {
    let response = HttpResponse::new(425, r#"{"status":425}"#);

    match retry_after {
        Some(value) => response.with_header("Retry-After", value),
        None => response,
    }
}

fn quick(transport: &Arc<FakeTransport>, clock: &Arc<FakeClock>) -> ista::Ista {
    build(
        transport,
        Config::new().with_retry_delay_milliseconds(0),
        Some(clock),
        None,
    )
}

fn averages_for(
    ista: &ista::Ista,
) -> impl Future<Output = ista::Result<ista::data::ConsumptionAverageResult>> + Send {
    ista.get_consumption_averages(
        "CUST-12345",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
        "nl",
    )
}

#[tokio::test]
async fn api_calls_carry_the_portal_headers_cookies_and_csrf_token() {
    let transport = transport(queued(successful_login(), vec![user_values()]));
    quick(&transport, &Arc::new(FakeClock::new()))
        .get_user_values()
        .await
        .unwrap();

    let request = &transport.requests()[4];

    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url, "https://mijn.ista.nl/api/Values/UserValues");
    assert_eq!(
        request.header("Authorization"),
        Some(BrowserHeaders::API_AUTHORIZATION)
    );
    assert_eq!(request.header("X-CSRF-TOKEN-ista-NL_TP"), Some(CSRF));
    assert_eq!(request.header("Content-Type"), Some("application/json"));
    assert_eq!(request.header("Sec-Fetch-Mode"), Some("cors"));
    assert_eq!(request.header("Sec-Fetch-Site"), Some("same-origin"));
    assert_eq!(request.body.as_deref(), Some("{}"));
    assert!(
        request
            .header("Cookie")
            .unwrap()
            .contains(".AspNetCore.Cookies=PLACEHOLDER")
    );
    assert!(
        !request
            .header("Cookie")
            .unwrap()
            .contains("AUTH_SESSION_ID")
    );
}

#[tokio::test]
async fn expired_session_triggers_exactly_one_relogin_counted_as_retry() {
    let transport = transport(queued(
        queued(successful_login(), vec![status(401)]),
        queued(successful_login(), vec![user_values()]),
    ));
    let ista = quick(&transport, &Arc::new(FakeClock::new()));

    let result = ista.get_user_values().await.unwrap();
    let stats = ista.stats();

    assert_eq!(result.customers[0].cuid, "CUST-12345");
    assert_eq!(transport.requests().len(), 10);
    assert_eq!(stats.requests, 10);
    assert_eq!(stats.retries, 1);
    assert_eq!(stats.content_failures, 1);
    assert_eq!(stats.successes, 7);
    assert_eq!(stats.session_resets, 2);
}

#[tokio::test]
async fn second_401_after_a_fresh_login_is_an_authentication_failure_not_a_loop() {
    let transport = transport(queued(
        queued(successful_login(), vec![status(401)]),
        queued(successful_login(), vec![status(401)]),
    ));

    let error = quick(&transport, &Arc::new(FakeClock::new()))
        .get_user_values()
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::Authentication {
            step: AuthenticationStep::Session,
            status: Some(401),
            ..
        }
    ));
    assert!(error.message().contains("right after a fresh login"));
    assert!(!error.message().contains(crate::common::PASSWORD));
    assert_eq!(transport.requests().len(), 10);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn non_401_errors_do_not_trigger_a_relogin() {
    let transport = transport(queued(successful_login(), vec![status(500)]));
    let ista = quick(&transport, &Arc::new(FakeClock::new()));

    let error = ista.get_user_values().await.unwrap_err();

    assert_eq!(error.status(), Some(500));
    assert_eq!(
        error.message(),
        "Ista UserValues request failed with HTTP 500."
    );
    assert_eq!(transport.requests().len(), 5);
    assert_eq!(ista.stats().retries, 0);
}

#[tokio::test]
async fn cached_session_is_reused_without_login_and_cookies_are_restored() {
    let cache = Arc::new(MemoryCache::new());
    let first = transport(queued(successful_login(), vec![user_values()]));
    build(&first, Config::new(), None, Some(&cache))
        .get_user_values()
        .await
        .unwrap();
    cache.delete("ista:user-values");

    let second = transport(vec![ok(fixture("consumption-averages.json"))]);
    averages_for(&build(&second, Config::new(), None, Some(&cache)))
        .await
        .unwrap();

    let requests = second.requests();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .header("Cookie")
            .unwrap()
            .contains(".AspNetCore.Cookies=PLACEHOLDER")
    );
    assert_eq!(requests[0].header("X-CSRF-TOKEN-ista-NL_TP"), Some(CSRF));
}

#[tokio::test]
async fn cached_session_that_yields_no_customers_triggers_a_relogin() {
    let cache = Arc::new(MemoryCache::new());
    let seeding = transport(queued(successful_login(), vec![user_values()]));
    averages_for(&build(&seeding, Config::new(), None, Some(&cache)))
        .await
        .unwrap();

    let second = transport(queued(
        queued(vec![ok(r#"{"Cus":[]}"#)], successful_login()),
        vec![user_values()],
    ));
    let result = build(&second, Config::new(), None, Some(&cache))
        .get_user_values()
        .await
        .unwrap();

    assert_eq!(result.customers.len(), 1);
    assert_eq!(second.requests().len(), 6);
}

#[tokio::test]
async fn fresh_login_that_yields_no_customers_is_accepted() {
    let transport = transport(queued(successful_login(), vec![ok(r#"{"Cus":[]}"#)]));

    let result = quick(&transport, &Arc::new(FakeClock::new()))
        .get_user_values()
        .await
        .unwrap();

    assert_eq!(result.customers.len(), 0);
}

#[tokio::test]
async fn session_is_refreshed_when_it_is_older_than_ten_minutes() {
    let clock = Arc::new(FakeClock::starting_at(1000.0));
    let transport = transport(queued(
        successful_login(),
        vec![
            user_values(),
            ok(""),
            ok(fixture("consumption-averages.json")),
        ],
    ));
    let ista = quick(&transport, &clock);

    ista.get_user_values().await.unwrap();
    clock.set_now(1000.0 + 601.0);
    averages_for(&ista).await.unwrap();

    let requests = transport.requests();
    assert_eq!(requests.len(), 7);
    assert_eq!(requests[5].method.as_str(), "GET");
    assert_eq!(
        requests[5].url,
        "https://mijn.ista.nl/api/Authorization/RefreshToken"
    );
    assert_eq!(
        requests[5].header("Authorization"),
        Some(BrowserHeaders::API_AUTHORIZATION)
    );
    assert_eq!(requests[5].header("X-CSRF-TOKEN-ista-NL_TP"), None);
}

#[tokio::test]
async fn session_is_not_refreshed_within_ten_minutes() {
    let clock = Arc::new(FakeClock::starting_at(1000.0));
    let transport = transport(queued(
        successful_login(),
        vec![user_values(), ok(fixture("consumption-averages.json"))],
    ));
    let ista = quick(&transport, &clock);

    ista.get_user_values().await.unwrap();
    clock.set_now(1000.0 + 599.0);
    averages_for(&ista).await.unwrap();

    assert_eq!(transport.requests().len(), 6);
}

#[tokio::test]
async fn failed_refresh_does_not_fail_the_call() {
    let clock = Arc::new(FakeClock::starting_at(1000.0));
    let transport = transport(queued(
        successful_login(),
        vec![
            user_values(),
            status(500),
            ok(fixture("consumption-averages.json")),
        ],
    ));
    let ista = quick(&transport, &clock);
    ista.get_user_values().await.unwrap();
    clock.set_now(2000.0);

    let result = averages_for(&ista).await.unwrap();

    assert_eq!(result.cur_start, "01-01-2026");
}

#[tokio::test]
async fn refresh_that_hits_the_request_window_fails_the_call() {
    let clock = Arc::new(FakeClock::starting_at(1000.0));
    let transport = transport(queued(successful_login(), vec![user_values(), ok("")]));
    let ista = build(
        &transport,
        Config::new().with_max_requests_per_window(5),
        Some(&clock),
        None,
    );
    ista.get_user_values().await.unwrap();
    clock.set_now(5000.0);

    let error = averages_for(&ista).await.unwrap_err();

    assert!(matches!(error, Error::RequestLimit { .. }));
}

#[tokio::test]
async fn refresh_session_calls_the_refresh_endpoint() {
    let transport = transport(queued(successful_login(), vec![ok("")]));

    quick(&transport, &Arc::new(FakeClock::new()))
        .refresh_session()
        .await
        .unwrap();

    let requests = transport.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(
        requests[4].url,
        "https://mijn.ista.nl/api/Authorization/RefreshToken"
    );
}

#[tokio::test]
async fn refresh_session_stores_the_session_in_the_cache() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(successful_login(), vec![ok("")]));

    build(&transport, Config::new(), None, Some(&cache))
        .refresh_session()
        .await
        .unwrap();

    assert_eq!(cache.get("ista:session").unwrap()["csrf"], CSRF);
}

#[tokio::test]
async fn month_values_polls_through_425_with_the_portal_backoff() {
    let clock = Arc::new(FakeClock::new());
    let transport = transport(queued(
        successful_login(),
        vec![
            not_ready(None),
            not_ready(None),
            not_ready(None),
            month_values(None),
        ],
    ));
    let ista = quick(&transport, &clock);

    let result = ista.get_monthly_consumption("CUST-12345").await.unwrap();

    assert_eq!(result.cuid, "CUST-12345");
    assert_eq!(clock.sleep_calls(), [2000, 4000, 8000]);
    assert!((ista.stats().total_sleep_ms - 14000.0).abs() < f64::EPSILON);
    assert_eq!(ista.stats().content_failures, 3);
}

#[tokio::test]
async fn month_values_backoff_is_capped_and_honours_retry_after() {
    let clock = Arc::new(FakeClock::new());
    let transport = transport(queued(
        successful_login(),
        vec![
            not_ready(Some("9")),
            not_ready(None),
            not_ready(None),
            not_ready(None),
            not_ready(Some("120")),
            month_values(None),
        ],
    ));

    quick(&transport, &clock)
        .get_monthly_consumption("CUST-12345")
        .await
        .unwrap();

    assert_eq!(clock.sleep_calls(), [9000, 4000, 8000, 15000, 15000]);
}

#[tokio::test]
async fn month_values_gives_up_with_not_ready_when_nothing_arrives() {
    let clock = Arc::new(FakeClock::new());
    let transport = transport(queued(
        successful_login(),
        vec![
            not_ready(Some("3")),
            not_ready(Some("3")),
            not_ready(Some("3")),
        ],
    ));
    let ista = build(
        &transport,
        Config::new().with_monthly_max_attempts(3),
        Some(&clock),
        None,
    );

    let error = ista
        .get_monthly_consumption("CUST-12345")
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::NotReady {
            retry_after_seconds: Some(3),
            ..
        }
    ));
    assert_eq!(error.status(), Some(425));
    assert_eq!(clock.sleep_calls(), [3000, 4000]);
}

#[tokio::test]
async fn month_values_returns_the_partial_result_when_a_later_poll_is_not_ready() {
    let clock = Arc::new(FakeClock::new());
    let transport = transport(queued(
        successful_login(),
        vec![month_values(Some(1)), not_ready(None)],
    ));
    let ista = build(
        &transport,
        Config::new().with_monthly_max_attempts(2),
        Some(&clock),
        None,
    );

    let result = ista.get_monthly_consumption("CUST-12345").await.unwrap();

    assert_eq!(result.has_months, 1);
}

#[tokio::test]
async fn month_values_returns_partial_data_when_attempts_run_out_and_does_not_cache_it() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(
        successful_login(),
        vec![month_values(Some(1)), month_values(Some(1))],
    ));
    let ista = build(
        &transport,
        Config::new().with_monthly_max_attempts(2),
        Some(&Arc::new(FakeClock::new())),
        Some(&cache),
    );

    let result = ista.get_monthly_consumption("CUST-12345").await.unwrap();

    assert_eq!(result.has_months, 1);
    assert!(result.has_months < result.show_months);
    assert!(!result.is_complete());
    assert!(cache.get("ista:monthly-consumption:CUST-12345").is_none());
}

#[tokio::test]
async fn month_values_polls_until_complete_and_caches_the_complete_result() {
    let cache = Arc::new(MemoryCache::new());
    let clock = Arc::new(FakeClock::new());
    let transport = transport(queued(
        successful_login(),
        vec![month_values(Some(1)), month_values(None)],
    ));

    let result = build(&transport, Config::new(), Some(&clock), Some(&cache))
        .get_monthly_consumption("CUST-12345")
        .await
        .unwrap();

    assert!(result.has_months >= result.show_months);
    assert_eq!(clock.sleep_calls(), [2000]);
    assert!(cache.get("ista:monthly-consumption:CUST-12345").is_some());
}

#[tokio::test]
async fn month_values_stops_polling_on_other_errors() {
    let transport = transport(queued(successful_login(), vec![status(500)]));

    let error = quick(&transport, &Arc::new(FakeClock::new()))
        .get_monthly_consumption("CUST-12345")
        .await
        .unwrap_err();

    assert_eq!(error.status(), Some(500));
}

#[tokio::test]
async fn consumption_averages_use_the_portal_payload() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("consumption-averages.json"))],
    ));

    let result = quick(&transport, &Arc::new(FakeClock::new()))
        .get_consumption_averages(
            "CUST-12345",
            date!(2025 - 01 - 01),
            date!(2025 - 12 - 31),
            "en",
        )
        .await
        .unwrap();

    assert_eq!(
        transport.requests()[4].json_body().unwrap(),
        json!({"LANG": "en", "Cuid": "CUST-12345", "PAR": {"start": "2025-01-01", "end": "2025-12-31", "cuid": "CUST-12345"}})
    );
    assert_eq!(result.normalized_value_for_service(1), Some(915.0));
    assert_eq!(result.normalized_value_for_service(99), None);
}

#[tokio::test]
async fn get_profile_reads_the_profile_fragment() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("profile.html"))],
    ));

    let profile = quick(&transport, &Arc::new(FakeClock::new()))
        .get_profile()
        .await
        .unwrap();

    let request = &transport.requests()[4];
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(request.url, "https://mijn.ista.nl/profile");
    assert_eq!(request.header("Referer"), Some("https://mijn.ista.nl/Home"));
    assert_eq!(profile.given_name, "Jan");
    assert_eq!(profile.family_name, "Jansen");
    assert_eq!(profile.username, "jan.jansen");
    assert_eq!(profile.email, "jan.jansen@example.invalid");
    assert_eq!(profile.phone, "0612345678");
    assert_eq!(profile.previous_visit, "01-01-2026 12:00");
    assert_eq!(profile.account_last_changed, "01-01-2025 12:00");
    assert!(profile.multi_factor_enabled);
}

#[tokio::test]
async fn get_profile_fails_when_the_fields_are_missing() {
    let transport = transport(queued(successful_login(), vec![ok("<html></html>")]));

    let error = quick(&transport, &Arc::new(FakeClock::new()))
        .get_profile()
        .await
        .unwrap_err();

    assert!(error.message().contains("Profile fields not found"));
}

#[tokio::test]
async fn get_settings_reads_the_selected_culture_and_options() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("settings.html"))],
    ));

    let settings = quick(&transport, &Arc::new(FakeClock::new()))
        .get_settings()
        .await
        .unwrap();

    assert_eq!(settings.culture, "nl-NL");
    assert_eq!(settings.available_cultures.len(), 3);
    assert_eq!(settings.available_cultures[2].code, "fr-FR");
    assert_eq!(
        settings.available_cultures[2].name,
        "fran\u{e7}ais (France) (fr-FR)"
    );
}

#[tokio::test]
async fn get_settings_fails_when_the_selector_is_missing() {
    let transport = transport(queued(successful_login(), vec![ok("<html></html>")]));

    let error = quick(&transport, &Arc::new(FakeClock::new()))
        .get_settings()
        .await
        .unwrap_err();

    assert!(error.message().contains("Culture selector not found"));
}

#[tokio::test]
async fn page_that_lands_on_the_login_host_triggers_one_relogin() {
    let transport = transport(queued(
        queued(
            successful_login(),
            vec![
                HttpResponse::new(302, "").with_header("Location", AUTH_URL),
                login_page(),
            ],
        ),
        queued(successful_login(), vec![ok(fixture("profile.html"))]),
    ));

    let profile = quick(&transport, &Arc::new(FakeClock::new()))
        .get_profile()
        .await
        .unwrap();

    assert_eq!(profile.given_name, "Jan");
    assert_eq!(transport.requests().len(), 11);
}

#[tokio::test]
async fn reset_session_forgets_cookies_and_cached_session_and_counts() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(successful_login(), vec![user_values()]));
    let ista = build(&transport, Config::new(), None, Some(&cache));
    ista.get_user_values().await.unwrap();
    let before = ista.stats().session_resets;

    ista.reset_session();

    assert_eq!(ista.stats().session_resets, before + 1);
    assert!(cache.get("ista:session").is_none());
}

#[tokio::test]
async fn after_reset_session_the_next_call_logs_in_again() {
    let transport = transport(queued(
        queued(successful_login(), vec![user_values()]),
        queued(successful_login(), vec![user_values()]),
    ));
    let ista = quick(&transport, &Arc::new(FakeClock::new()));
    ista.get_user_values().await.unwrap();

    ista.reset_session();
    ista.get_user_values().await.unwrap();

    assert_eq!(transport.requests().len(), 10);
}

#[tokio::test]
async fn reset_stats_zeroes_everything() {
    let transport = transport(queued(successful_login(), vec![user_values()]));
    let ista = quick(&transport, &Arc::new(FakeClock::new()));
    ista.get_user_values().await.unwrap();

    ista.reset_stats();

    assert_eq!(ista.stats(), ista::Stats::default());
}

#[tokio::test]
async fn transport_errors_are_retried_during_api_calls() {
    let clock = Arc::new(FakeClock::new());
    let transport = transport(successful_login());
    transport.push(Err(TransportError::new("boom")));
    transport.push(Ok(
        HttpResponse::new(503, "").with_header("Retry-After", "2")
    ));
    transport.push(Ok(user_values()));
    let ista = build(
        &transport,
        Config::new()
            .with_max_retries(3)
            .with_retry_delay_milliseconds(0),
        Some(&clock),
        None,
    );

    ista.get_user_values().await.unwrap();

    assert_eq!(ista.stats().retries, 2);
    assert_eq!(clock.sleep_calls(), [2000]);
}

#[tokio::test]
async fn rate_limit_after_exhausted_retries_exposes_retry_after() {
    let transport = transport(queued(
        successful_login(),
        vec![HttpResponse::new(429, "").with_header("Retry-After", "30")],
    ));

    let error = quick(&transport, &Arc::new(FakeClock::new()))
        .get_user_values()
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::RateLimit {
            retry_after_seconds: Some(30),
            ..
        }
    ));
    assert_eq!(error.retry_after_seconds(), Some(30));
}

#[tokio::test]
async fn request_window_limit_stops_further_requests() {
    let transport = transport(successful_login());
    let ista = build(
        &transport,
        Config::new().with_max_requests_per_window(3),
        Some(&Arc::new(FakeClock::new())),
        None,
    );

    let error = ista.get_user_values().await.unwrap_err();

    assert!(matches!(error, Error::RequestLimit { .. }));
    assert!(error.message().contains("request window limit exceeded"));
    assert_eq!(ista.stats().failures, 1);
}
