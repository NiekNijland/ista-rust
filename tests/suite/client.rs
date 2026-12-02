//! Client behaviour over the happy paths: DTO hydration, payloads, caching and error mapping.

use std::sync::Arc;

use ista::IstaClient;
use ista::support::MemoryCache;
use ista::testing::FakeTransport;
use ista::{Config, Error};
use time::macros::date;

use crate::common::{
    build, fixture, ista, ok, queued, status, successful_login, transport, user_values,
};

fn api_request(transport: &Arc<FakeTransport>, index: usize) -> serde_json::Value {
    transport.requests()[index].json_body().unwrap()
}

#[tokio::test]
async fn get_user_values_returns_correct_dtos() {
    let transport = transport(queued(successful_login(), vec![user_values()]));

    let result = ista(&transport).get_user_values().await.unwrap();

    assert_eq!(result.customers.len(), 1);
    assert_eq!(result.customers[0].cuid, "CUST-12345");
    assert_eq!(result.customers[0].consumption.services.len(), 1);
    assert_eq!(result.customers[0].consumption.services[0].total_now, 250);
    assert_eq!(
        result.customers[0].consumption.services[0].total_previous,
        230
    );
    assert_eq!(
        result.customers[0].consumption.services[0]
            .current_meters
            .len(),
        2
    );
}

#[tokio::test]
async fn get_consumption_averages_sends_the_correct_payload() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("consumption-averages.json"))],
    ));

    let result = ista(&transport)
        .get_consumption_averages(
            "CUST-12345",
            date!(2024 - 01 - 01),
            date!(2024 - 12 - 31),
            "nl",
        )
        .await
        .unwrap();

    assert_eq!(result.normalized_value(1), Some(915));
    assert_eq!(transport.requests().len(), 5);
    assert_eq!(
        api_request(&transport, 4),
        serde_json::json!({
            "LANG": "nl",
            "Cuid": "CUST-12345",
            "PAR": {"start": "2024-01-01", "end": "2024-12-31", "cuid": "CUST-12345"},
        })
    );
}

#[tokio::test]
async fn transport_failure_is_an_error_naming_the_step() {
    let transport = transport(successful_login());
    transport.push(Err(ista::support::TransportError::new(
        "Connection refused",
    )));

    let error = ista(&transport).get_user_values().await.unwrap_err();

    assert!(matches!(error, Error::Transport { .. }));
    assert!(error.message().contains("Ista UserValues request failed"));
}

#[tokio::test]
async fn invalid_json_is_an_error() {
    let transport = transport(queued(successful_login(), vec![ok("not-json")]));

    let error = ista(&transport).get_user_values().await.unwrap_err();

    assert!(error.message().contains("Failed to decode API response"));
}

#[tokio::test]
async fn a_json_scalar_is_not_a_valid_response() {
    let transport = transport(queued(successful_login(), vec![ok("42")]));

    let error = ista(&transport).get_user_values().await.unwrap_err();

    assert_eq!(error.message(), "API did not return a valid response.");
}

#[tokio::test]
async fn a_json_list_is_treated_as_an_empty_object() {
    let transport = transport(queued(successful_login(), vec![ok("[1, 2]")]));

    let result = ista(&transport).get_user_values().await.unwrap();

    assert_eq!(result.customers.len(), 0);
}

#[tokio::test]
async fn unparsable_customer_dates_are_an_error() {
    let body = r#"{"Cus": [{"Cuid": "c", "curConsumption": {"CurStart": "yesterday", "CurEnd": "31-12-2024"}}]}"#;
    let transport = transport(queued(successful_login(), vec![ok(body)]));

    let error = ista(&transport).get_user_values().await.unwrap_err();

    assert_eq!(
        error.message(),
        "Failed to parse date 'yesterday'. Expected format: dd-mm-YYYY."
    );
}

#[tokio::test]
async fn no_content_response_returns_an_empty_result() {
    let transport = transport(queued(successful_login(), vec![status(204)]));

    let result = ista(&transport)
        .get_consumption_averages(
            "CUST-12345",
            date!(2024 - 01 - 01),
            date!(2024 - 12 - 31),
            "nl",
        )
        .await
        .unwrap();

    assert_eq!(result.averages.len(), 0);
    assert_eq!(result.normalized_value(1), None);
}

#[tokio::test]
async fn responses_are_cached() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(successful_login(), vec![user_values()]));
    let ista = build(&transport, Config::new(), None, Some(&cache));

    let first = ista.get_user_values().await.unwrap();
    let second = ista.get_user_values().await.unwrap();

    assert_eq!(first, second);
    assert_eq!(transport.requests().len(), 5);
    assert!(cache.has("ista:user-values"));
}

#[tokio::test]
async fn the_session_is_reused_across_calls() {
    let transport = transport(queued(
        successful_login(),
        vec![user_values(), ok(fixture("consumption-averages.json"))],
    ));
    let ista = ista(&transport);

    ista.get_user_values().await.unwrap();
    ista.get_consumption_averages(
        "CUST-12345",
        date!(2024 - 01 - 01),
        date!(2024 - 12 - 31),
        "nl",
    )
    .await
    .unwrap();

    assert_eq!(transport.requests().len(), 6);
}

#[tokio::test]
async fn get_monthly_consumption_returns_correct_dtos() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("month-values.json"))],
    ));

    let result = ista(&transport)
        .get_monthly_consumption("CUST-12345")
        .await
        .unwrap();

    assert_eq!(result.cuid, "CUST-12345");
    assert_eq!(result.show_months, 36);
    assert_eq!(result.months.len(), 2);
    assert_eq!(result.months[0].year, 2026);
    assert_eq!(result.months[0].month, 3);
    assert_eq!(result.months[0].service_consumptions.len(), 1);
    assert_eq!(
        api_request(&transport, 4),
        serde_json::json!({"Cuid": "CUST-12345"})
    );
}

#[tokio::test]
async fn monthly_consumption_is_cached() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("month-values.json"))],
    ));
    let ista = build(&transport, Config::new(), None, Some(&cache));

    let first = ista.get_monthly_consumption("CUST-12345").await.unwrap();
    let second = ista.get_monthly_consumption("CUST-12345").await.unwrap();

    assert_eq!(first.to_value(), second.to_value());
    assert_eq!(transport.requests().len(), 5);
}

#[tokio::test]
async fn get_consumption_values_returns_correct_dtos_and_sends_the_payload() {
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("consumption-values.json"))],
    ));

    let result = ista(&transport)
        .get_consumption_values(
            "CUST-12345",
            2025,
            "2025-01-01T00:00:00",
            "2025-12-31T00:00:00",
        )
        .await
        .unwrap();

    assert_eq!(result.cur_start, "01-01-2025");
    assert_eq!(result.cur_end, "31-12-2025");
    assert_eq!(result.services.len(), 1);
    assert_eq!(result.services[0].id, 1);
    assert_eq!(
        api_request(&transport, 4),
        serde_json::json!({
            "Cuid": "CUST-12345",
            "Billingperiod": {"y": 2025, "s": "2025-01-01T00:00:00", "e": "2025-12-31T00:00:00"},
        })
    );
}

#[tokio::test]
async fn consumption_values_are_cached() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("consumption-values.json"))],
    ));
    let ista = build(&transport, Config::new(), None, Some(&cache));

    let first = ista
        .get_consumption_values(
            "CUST-12345",
            2025,
            "2025-01-01T00:00:00",
            "2025-12-31T00:00:00",
        )
        .await
        .unwrap();
    let second = ista
        .get_consumption_values(
            "CUST-12345",
            2025,
            "2025-01-01T00:00:00",
            "2025-12-31T00:00:00",
        )
        .await
        .unwrap();

    assert_eq!(first.to_value(), second.to_value());
    assert!(
        cache
            .has("ista:consumption-values:CUST-12345:2025:2025-01-01T00:00:00:2025-12-31T00:00:00")
    );
}

#[tokio::test]
async fn consumption_averages_are_cached_under_the_date_key() {
    let cache = Arc::new(MemoryCache::new());
    let transport = transport(queued(
        successful_login(),
        vec![ok(fixture("consumption-averages.json"))],
    ));

    build(&transport, Config::new(), None, Some(&cache))
        .get_consumption_averages("c", date!(2025 - 01 - 01), date!(2025 - 12 - 31), "nl")
        .await
        .unwrap();

    assert!(cache.has("ista:consumption-averages:c:2025-01-01:2025-12-31"));
}
