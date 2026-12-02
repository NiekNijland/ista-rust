//! Configuration validation and the real transport constructor.

use ista::support::ReqwestTransport;
use ista::{Config, Error, Ista};

#[test]
fn defaults_match_the_php_package() {
    let config = Config::new();

    assert_eq!(config.cache_ttl, 3600);
    assert!((config.request_timeout_seconds - 10.0).abs() < f64::EPSILON);
    assert_eq!(config.max_retries, 0);
    assert_eq!(config.retry_delay_milliseconds, 200);
    assert_eq!(config.request_delay_milliseconds, 0);
    assert_eq!(config.request_delay_jitter_milliseconds, 0);
    assert_eq!(config.max_requests_per_window, 0);
    assert_eq!(config.monthly_max_attempts, 10);
    assert_eq!(config.proxy_url, None);
    assert_eq!(config.default_headers.len(), 0);
    assert!(config.validate().is_ok());
}

#[test]
fn builder_methods_set_every_option() {
    let config = Config::new()
        .with_cache_ttl(5)
        .with_request_timeout_seconds(2.5)
        .with_max_retries(3)
        .with_retry_delay_milliseconds(7)
        .with_default_headers([("A", "b")])
        .with_request_delay_milliseconds(8)
        .with_request_delay_jitter_milliseconds(9)
        .with_max_requests_per_window(10)
        .with_proxy_url("http://127.0.0.1:8080")
        .with_monthly_max_attempts(4);

    assert_eq!(config.cache_ttl, 5);
    assert_eq!(config.max_retries, 3);
    assert_eq!(
        config.default_headers.get("A").map(String::as_str),
        Some("b")
    );
    assert_eq!(config.request_delay_jitter_milliseconds, 9);
    assert_eq!(config.monthly_max_attempts, 4);
    assert!(config.validate().is_ok());
}

#[test]
fn invalid_options_are_rejected() {
    for config in [
        Config::new().with_request_timeout_seconds(0.0),
        Config::new().with_request_timeout_seconds(-1.0),
        Config::new().with_request_timeout_seconds(f64::NAN),
        Config::new().with_monthly_max_attempts(0),
        Config::new().with_proxy_url("not a url"),
        Config::new().with_proxy_url("http://"),
    ] {
        assert!(
            matches!(config.validate(), Err(Error::Configuration { .. })),
            "{config:?} should be rejected"
        );
    }
}

#[test]
fn the_builder_validates_the_config() {
    let error = Ista::builder("a", "b")
        .config(Config::new().with_monthly_max_attempts(0))
        .build()
        .unwrap_err();

    assert_eq!(error.message(), "monthlyMaxAttempts must be 1 or greater");
}

#[test]
fn the_default_client_builds_and_hides_credentials_in_debug() {
    let ista = Ista::new("user@example.invalid", "s3cret-value").unwrap();
    let debug = format!("{ista:?}");

    assert!(!debug.contains("s3cret-value"));
    assert!(!debug.contains("user@example.invalid"));
    assert_eq!(ista.config(), &Config::new());
}

#[test]
fn the_reqwest_transport_accepts_proxies_and_rejects_garbage() {
    assert!(ReqwestTransport::new(5.0, Some("socks5://127.0.0.1:9050")).is_ok());
    assert!(ReqwestTransport::new(5.0, None).is_ok());
    assert!(matches!(
        ReqwestTransport::new(5.0, Some("::not a proxy::")),
        Err(Error::Configuration { .. })
    ));
}

#[test]
fn error_helpers_expose_status_step_and_kind() {
    let not_ready = Error::not_ready("m", "MonthValues", Some(4));
    let rate = Error::rate_limit("m", "X", None);
    let http = Error::http("m", 500, "Y");

    assert_eq!(not_ready.status(), Some(425));
    assert_eq!(not_ready.step(), Some("MonthValues"));
    assert_eq!(not_ready.retry_after_seconds(), Some(4));
    assert!(not_ready.is_not_ready() && not_ready.is_http());
    assert_eq!(rate.status(), Some(429));
    assert_eq!(rate.retry_after_seconds(), None);
    assert_eq!(http.step(), Some("Y"));
    assert!(!http.is_not_ready() && !http.is_authentication());
    assert_eq!(Error::client("c").status(), None);
    assert_eq!(Error::client("c").step(), None);
    assert!(!Error::client("c").is_http());
    assert_eq!(Error::configuration("cfg").message(), "cfg");
}
