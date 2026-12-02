//! Live tests against mijn.ista.nl with your own account. Every test is `#[ignore]`d.
//!
//! ```text
//! ISTA_USERNAME=... ISTA_PASSWORD=... cargo test --all-features --test live -- --ignored
//! ```
//!
//! The credentials are read from the environment only and are never written anywhere. The login
//! chain has not been verified against the live site, so a failure in the login step is
//! information worth reporting.
#![cfg(test)]
#![cfg(feature = "testing")]

use std::sync::Arc;

use ista::data::{ConsumptionAverageResult, Customer};
use ista::support::{Cache, MemoryCache};
use ista::{Config, Error, Ista, IstaClient};

fn credentials() -> Option<(String, String)> {
    let username = std::env::var("ISTA_USERNAME")
        .ok()
        .filter(|value| !value.is_empty());
    let password = std::env::var("ISTA_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty());

    username.zip(password)
}

fn client(cache: Option<&Arc<MemoryCache>>) -> Option<Ista> {
    let Some((username, password)) = credentials() else {
        eprintln!("ISTA_USERNAME and ISTA_PASSWORD environment variables are required.");
        return None;
    };

    let mut builder = Ista::builder(username, password).config(
        Config::new()
            .with_max_retries(2)
            .with_request_delay_milliseconds(250)
            .with_monthly_max_attempts(20),
    );

    if let Some(cache) = cache {
        builder = builder.cache(Arc::<MemoryCache>::clone(cache));
    }

    Some(builder.build().expect("client builds"))
}

async fn first_customer(ista: &Ista) -> Customer {
    let result = ista.get_user_values().await.expect("user values");

    result
        .customers
        .into_iter()
        .next()
        .expect("account should have at least one customer")
}

async fn averages(ista: &Ista, customer: &Customer) -> ConsumptionAverageResult {
    ista.get_consumption_averages(
        &customer.cuid,
        customer.consumption.start,
        customer.consumption.end,
        "nl",
    )
    .await
    .expect("consumption averages")
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn get_user_values_returns_customers_with_valid_periods() {
    let Some(ista) = client(None) else { return };

    let result = ista.get_user_values().await.unwrap();
    let customer = result.customers.first().expect("at least one customer");

    assert_ne!(customer.cuid.len(), 0);
    assert!(customer.consumption.end > customer.consumption.start);
    assert_ne!(customer.consumption.services.len(), 0);
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn services_have_meters_with_ids_and_positions() {
    let Some(ista) = client(None) else { return };
    let customer = first_customer(&ista).await;
    let service = &customer.consumption.services[0];

    assert_ne!(service.current_meters.len(), 0);
    assert_ne!(service.current_meters[0].meter_id.len(), 0);
    assert_ne!(service.current_meters[0].position.len(), 0);
    assert!(service.total_now >= 0);
    assert!(service.total_previous >= 0);
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn consumption_averages_have_a_period_and_safe_accessors() {
    let Some(ista) = client(None) else { return };
    let customer = first_customer(&ista).await;

    let result = averages(&ista, &customer).await;

    assert_eq!(result.normalized_value(999), None);
    if result.averages.is_empty() {
        assert_eq!(result.normalized_value(0), None);
    } else {
        assert!(result.averages[0].contains_key("NormalizedValue"));
    }
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn results_round_trip_through_to_value() {
    let Some(ista) = client(None) else { return };
    let customer = first_customer(&ista).await;

    let user_values = ista.get_user_values().await.unwrap();
    let averages = averages(&ista, &customer).await;

    assert_eq!(
        ista::data::UserValuesResult::from_value(&user_values.to_value()).unwrap(),
        user_values
    );
    assert_eq!(
        ConsumptionAverageResult::from_value(&averages.to_value()),
        averages
    );
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn second_calls_are_served_from_the_cache() {
    let cache = Arc::new(MemoryCache::new());
    let Some(ista) = client(Some(&cache)) else {
        return;
    };

    let first = ista.get_user_values().await.unwrap();
    assert!(cache.has("ista:user-values"));
    let second = ista.get_user_values().await.unwrap();

    assert_eq!(first, second);
}

#[tokio::test]
#[ignore = "needs the live site (uses deliberately wrong credentials)"]
async fn invalid_credentials_are_an_authentication_error() {
    let ista = Ista::new("invalid@example.invalid", "wrong-password").unwrap();

    let error = ista.get_user_values().await.unwrap_err();

    assert!(matches!(error, Error::Authentication { .. }), "{error:?}");
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn a_new_client_reuses_the_cached_session() {
    let cache = Arc::new(MemoryCache::new());
    let Some(first) = client(Some(&cache)) else {
        return;
    };
    first.get_user_values().await.unwrap();
    cache.delete("ista:user-values");

    let second = client(Some(&cache)).expect("credentials were present a moment ago");
    second.get_user_values().await.unwrap();

    assert_eq!(second.stats().session_resets, 0);
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn refresh_session_succeeds() {
    let Some(ista) = client(None) else { return };

    ista.refresh_session().await.unwrap();

    assert_eq!(ista.stats().failures, 0);
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn profile_and_settings_can_be_read() {
    let Some(ista) = client(None) else { return };

    let profile = ista.get_profile().await.unwrap();
    let settings = ista.get_settings().await.unwrap();

    assert_ne!(profile.username.len(), 0);
    assert_ne!(settings.culture.len(), 0);
    assert_ne!(settings.available_cultures.len(), 0);
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn monthly_consumption_has_the_expected_structure() {
    let Some(ista) = client(None) else { return };
    let customer = first_customer(&ista).await;

    let result = match ista.get_monthly_consumption(&customer.cuid).await {
        Ok(result) => result,
        Err(error) if error.is_not_ready() => {
            eprintln!("The server is still preparing the monthly data (HTTP 425).");
            return;
        }
        Err(error) => panic!("monthly consumption failed: {error}"),
    };

    assert_eq!(result.cuid, customer.cuid);
    assert!(result.show_months > 0 && result.has_months > 0);
    assert_ne!(result.years.len(), 0);
    let month = &result.months[0];
    assert!(month.year > 0 && (1..=12).contains(&month.month));
    let service = &month.service_consumptions[0];
    assert!(service.service_id > 0);
    assert!(service.device_consumptions[0].id > 0);
    assert_ne!(service.device_consumptions[0].room_description.len(), 0);
    assert_eq!(
        ista::data::MonthlyConsumptionResult::from_value(&result.to_value()),
        result
    );
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn complete_monthly_consumption_is_cached() {
    let cache = Arc::new(MemoryCache::new());
    let Some(ista) = client(Some(&cache)) else {
        return;
    };
    let customer = first_customer(&ista).await;

    let Ok(first) = ista.get_monthly_consumption(&customer.cuid).await else {
        return;
    };
    let key = format!("ista:monthly-consumption:{}", customer.cuid);

    assert_eq!(cache.has(&key), first.is_complete());
}

#[tokio::test]
#[ignore = "needs ISTA_USERNAME and ISTA_PASSWORD and the live site"]
async fn consumption_values_work_for_a_billing_period_and_are_cached() {
    let cache = Arc::new(MemoryCache::new());
    let Some(ista) = client(Some(&cache)) else {
        return;
    };
    let customer = first_customer(&ista).await;
    let period = &customer.consumption.billing_periods[0];

    let first = ista
        .get_consumption_values(&customer.cuid, period.year, &period.start, &period.end)
        .await
        .unwrap();
    let second = ista
        .get_consumption_values(&customer.cuid, period.year, &period.start, &period.end)
        .await
        .unwrap();

    assert_ne!(first.cur_start.len(), 0);
    assert_ne!(first.cur_end.len(), 0);
    assert_ne!(first.services.len(), 0);
    assert_eq!(first, second);
    assert_eq!(
        ista::data::ConsumptionValuesResult::from_value(&first.to_value()),
        first
    );
}
