//! The test doubles shipped with the crate.

use std::sync::Arc;

use ista::support::{Clock, HttpRequest, HttpResponse, HttpTransport, Method, TransportError};
use ista::testing::{
    ConsumptionAverageResultFactory, ConsumptionValuesResultFactory, FakeClock, FakeIsta,
    FakeTransport, MonthlyConsumptionResultFactory, ProfileFactory, RecordedArgument,
    SettingsFactory, UserValuesResultFactory,
};
use ista::{Error, IstaClient, Stats};
use time::macros::date;

fn request(url: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Get,
        url: url.to_owned(),
        headers: vec![("X-A".to_owned(), "1".to_owned())],
        body: None,
    }
}

#[tokio::test]
async fn fake_ista_returns_seeded_results_in_fifo_order() {
    let fake = FakeIsta::new();
    fake.seed_user_values_result(UserValuesResultFactory::make())
        .seed_user_values_result(ista::data::UserValuesResult {
            display_name: "second".to_owned(),
            ..UserValuesResultFactory::make()
        });

    assert_eq!(
        fake.get_user_values().await.unwrap().display_name,
        "John Doe"
    );
    assert_eq!(fake.get_user_values().await.unwrap().display_name, "second");
    assert_eq!(
        fake.get_user_values().await.unwrap_err().message(),
        "No UserValuesResult seeded in FakeIsta"
    );
}

#[tokio::test]
async fn fake_ista_serves_every_operation() {
    let fake = FakeIsta::new();
    fake.seed_consumption_average_result(ConsumptionAverageResultFactory::make())
        .seed_monthly_consumption_result(MonthlyConsumptionResultFactory::make())
        .seed_consumption_values_result(ConsumptionValuesResultFactory::make())
        .seed_profile(ProfileFactory::make())
        .seed_settings(SettingsFactory::make());

    fake.get_consumption_averages("c", date!(2024 - 01 - 01), date!(2024 - 12 - 31), "nl")
        .await
        .unwrap();
    fake.get_monthly_consumption("c").await.unwrap();
    fake.get_consumption_values("c", 2024, "s", "e")
        .await
        .unwrap();
    assert_eq!(fake.get_profile().await.unwrap().given_name, "Jan");
    assert_eq!(fake.get_settings().await.unwrap().culture, "nl-NL");
    fake.refresh_session().await.unwrap();

    let calls = fake.recorded_calls();
    assert_eq!(calls.len(), 6);
    assert_eq!(calls[0].method, "get_consumption_averages");
    assert_eq!(
        calls[0].arguments,
        vec![
            RecordedArgument::Text("c".to_owned()),
            RecordedArgument::Date(date!(2024 - 01 - 01)),
            RecordedArgument::Date(date!(2024 - 12 - 31)),
            RecordedArgument::Text("nl".to_owned()),
        ]
    );
    assert_eq!(calls[2].arguments[1], RecordedArgument::Integer(2024));
}

#[tokio::test]
async fn fake_ista_reports_missing_seeds_per_operation() {
    let fake = FakeIsta::new();

    for (error, expected) in [
        (
            fake.get_consumption_averages("c", date!(2024 - 01 - 01), date!(2024 - 12 - 31), "nl")
                .await
                .unwrap_err(),
            "No ConsumptionAverageResult seeded in FakeIsta",
        ),
        (
            fake.get_monthly_consumption("c").await.unwrap_err(),
            "No MonthlyConsumptionResult seeded in FakeIsta",
        ),
        (
            fake.get_consumption_values("c", 1, "s", "e")
                .await
                .unwrap_err(),
            "No ConsumptionValuesResult seeded in FakeIsta",
        ),
        (
            fake.get_profile().await.unwrap_err(),
            "No Profile seeded in FakeIsta",
        ),
        (
            fake.get_settings().await.unwrap_err(),
            "No Settings seeded in FakeIsta",
        ),
    ] {
        assert_eq!(error.message(), expected);
    }
}

#[tokio::test]
async fn fake_ista_should_throw_fails_every_call_and_still_records() {
    let fake = FakeIsta::new();
    fake.seed_profile(ProfileFactory::make());
    fake.should_throw(Error::rate_limit("slow down", "X", Some(3)));

    let error = fake.get_profile().await.unwrap_err();
    assert!(fake.refresh_session().await.is_err());

    assert_eq!(error.retry_after_seconds(), Some(3));
    fake.assert_called_times("get_profile", 1);
    fake.assert_called("refresh_session");
}

#[test]
fn fake_ista_tracks_stats_and_sessions() {
    let fake = FakeIsta::new();
    fake.seed_stats(Stats {
        requests: 5,
        ..Stats::default()
    });

    assert_eq!(fake.stats().requests, 5);
    fake.reset_session();
    assert_eq!(fake.stats().session_resets, 1);
    fake.reset_stats();
    assert_eq!(fake.stats(), Stats::default());
    fake.assert_called_times("stats", 3);
    fake.assert_called("reset_stats");
    fake.assert_called("reset_session");
    fake.assert_not_called("get_profile");
}

#[test]
#[should_panic(expected = "Expected method [get_profile] to have been called, but it was not.")]
fn assert_called_panics_when_not_called() {
    FakeIsta::new().assert_called("get_profile");
}

#[test]
#[should_panic(expected = "to not have been called, but it was.")]
fn assert_not_called_panics_when_called() {
    let fake = FakeIsta::new();
    let _ = fake.stats();
    fake.assert_not_called("stats");
}

#[test]
#[should_panic(expected = "called 1 time(s)")]
fn assert_called_times_panics_on_mismatch() {
    let fake = FakeIsta::new();
    let _ = fake.stats();
    fake.assert_called_times("stats", 2);
}

#[tokio::test]
async fn fake_transport_replays_replies_and_records_requests() {
    let transport = FakeTransport::new()
        .with_response(
            HttpResponse::new(200, "one")
                .with_header("A", "1")
                .with_header("a", "2"),
        )
        .with_error("boom");
    transport.push_responder(|request| Ok(HttpResponse::new(201, request.url.clone())));

    let first = transport
        .send(request("https://a.example/1"))
        .await
        .unwrap();
    let second = transport.send(request("https://a.example/2")).await;
    let third = transport
        .send(request("https://a.example/3"))
        .await
        .unwrap();
    let fourth = transport.send(request("https://a.example/4")).await;

    assert_eq!(first.header("a"), Some("1"));
    assert_eq!(first.header_all("A"), ["1", "2"]);
    assert_eq!(second, Err(TransportError::new("boom")));
    assert_eq!(third.body, "https://a.example/3");
    assert_eq!(fourth.unwrap_err().message, "No queued mock response");
    assert_eq!(transport.requests().len(), 4);
    assert_eq!(transport.requests()[0].header("x-a"), Some("1"));
    assert_eq!(transport.remaining(), 0);
    assert!(format!("{transport:?}").contains("FakeTransport"));
}

#[tokio::test]
async fn fake_clock_records_sleeps_and_advances_time() {
    let clock = Arc::new(FakeClock::starting_at(100.0));

    clock.sleep_milliseconds(1500).await;
    clock.sleep_milliseconds(500).await;

    assert_eq!(clock.sleep_calls(), [1500, 500]);
    assert!((clock.now() - 102.0).abs() < 1e-9);
    clock.set_now(5.0);
    assert!((clock.now() - 5.0).abs() < f64::EPSILON);
}

#[test]
fn http_request_helpers_decode_bodies() {
    let mut form = request("https://a.example/");
    form.body = Some("a=1&b=x+y%21".to_owned());
    let mut json = request("https://a.example/");
    json.body = Some(r#"{"k": [1]}"#.to_owned());

    assert_eq!(
        form.form_fields(),
        vec![
            ("a".to_owned(), "1".to_owned()),
            ("b".to_owned(), "x y!".to_owned())
        ]
    );
    assert_eq!(json.json_body().unwrap()["k"][0], 1);
    assert_eq!(request("https://a.example/").form_fields().len(), 0);
    assert_eq!(request("https://a.example/").json_body(), None);
    assert_eq!(Method::Post.as_str(), "POST");
}

#[test]
fn debug_output_never_shows_secrets() {
    let mut secret_request = request("https://a.example/");
    secret_request.headers = vec![("Cookie".to_owned(), "sid=SECRET".to_owned())];
    secret_request.body = Some("password=SECRET".to_owned());
    let response = HttpResponse::new(200, "csrf SECRET").with_header("Set-Cookie", "sid=SECRET");
    let cache = ista::support::MemoryCache::new();
    ista::support::Cache::set(
        &cache,
        "ista:session",
        serde_json::json!({"csrf": "SECRET"}),
        60,
    );
    let mut jar = ista::support::CookieStore::new();
    jar.capture("https://a.example/", &["sid=SECRET"], 0.0);
    let config = ista::Config::new()
        .with_proxy_url("http://user:SECRET@proxy.example:8080")
        .with_default_headers([("Authorization", "SECRET")]);
    let transport_response = ista::support::TransportResponse {
        status: 200,
        body: "SECRET".to_owned(),
        url: "https://a.example/".to_owned(),
    };

    for debug in [
        format!("{secret_request:?}"),
        format!("{response:?}"),
        format!("{cache:?}"),
        format!("{jar:?}"),
        format!("{config:?}"),
        format!("{transport_response:?}"),
        format!("{:?}", ista::support::Session::new("SECRET", "SECRET", 0.0)),
    ] {
        assert!(!debug.contains("SECRET"), "{debug}");
    }
}
