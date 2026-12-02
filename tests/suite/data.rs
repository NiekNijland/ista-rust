//! Hydration, serialisation and the PHP style casting of the typed values.

use ista::data::{
    BillingPeriod, BillingService, ConsumptionAverageResult, ConsumptionPeriod,
    ConsumptionValuesResult, Culture, Customer, Meter, MonthlyConsumption,
    MonthlyConsumptionResult, MonthlyDeviceConsumption, MonthlyServiceConsumption, Profile,
    ServiceComparison, Settings, UserValuesResult,
};
use ista::testing::{
    BillingPeriodFactory, BillingServiceFactory, ConsumptionAverageResultFactory,
    ConsumptionPeriodFactory, ConsumptionValuesResultFactory, CustomerFactory, MeterFactory,
    MonthlyConsumptionFactory, MonthlyConsumptionResultFactory, MonthlyDeviceConsumptionFactory,
    MonthlyServiceConsumptionFactory, ProfileFactory, ServiceComparisonFactory, SettingsFactory,
    UserValuesResultFactory,
};
use serde_json::{Value, json};
use time::macros::date;

use crate::common::fixture;

fn json_fixture(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap()
}

#[test]
fn user_values_fixture_round_trips_through_to_value() {
    let original = json_fixture("user-values.json");

    let result = UserValuesResult::from_value(&original).unwrap();
    let again = UserValuesResult::from_value(&result.to_value()).unwrap();

    assert_eq!(result, again);
    assert_eq!(result.display_name, "John Doe");
    assert_eq!(result.customers[0].consumption.billing_periods.len(), 2);
    assert_eq!(result.customers[0].consumption.billing_services.len(), 2);
    assert_eq!(result.customers[0].consumption.start, date!(2024 - 01 - 01));
    assert_eq!(result.customers[0].consumption.end, date!(2024 - 12 - 31));
}

#[test]
fn to_value_uses_the_portal_keys() {
    let value = UserValuesResult::from_value(&json_fixture("user-values.json"))
        .unwrap()
        .to_value();

    assert_eq!(value["Cus"][0]["curConsumption"]["CurStart"], "01-01-2024");
    assert!(
        value["Cus"][0]["curConsumption"]["ServicesComp"][0]["CurMeters"][0]
            .get("CCDValue")
            .is_some()
    );
}

#[test]
fn consumption_values_fixture_round_trips() {
    let result = ConsumptionValuesResult::from_value(&json_fixture("consumption-values.json"));

    assert_eq!(
        ConsumptionValuesResult::from_value(&result.to_value()),
        result
    );
    assert_eq!(result.services[0].current_meters[0].begin_value, 250);
    assert!((result.services[0].current_meters[0].calc_factor - 1.2).abs() < f64::EPSILON);
}

#[test]
fn monthly_fixture_round_trips() {
    let result = MonthlyConsumptionResult::from_value(&json_fixture("month-values.json"));

    assert_eq!(
        MonthlyConsumptionResult::from_value(&result.to_value()),
        result
    );
    assert!(result.is_complete());
    assert_eq!(result.years, [2026, 2025, 2024]);
    assert_eq!(
        result.months[0].service_consumptions[0].device_consumptions[0].room_description,
        "Hal"
    );
}

#[test]
fn averages_fixture_round_trips() {
    let result = ConsumptionAverageResult::from_value(&json_fixture("consumption-averages.json"));

    assert_eq!(
        ConsumptionAverageResult::from_value(&result.to_value()),
        result
    );
    assert_eq!(result.cur_end, "03-07-2026");
    assert_eq!(result.normalized_value(0), Some(116));
    assert_eq!(result.normalized_value(5), None);
    assert_eq!(result.normalized_value_for_service(901), Some(116.732));
}

#[test]
fn averages_without_normalized_value_yield_none() {
    let result = ConsumptionAverageResult::from_value(&json!({
        "Averages": [{"BillingServiceId": 1, "NormalizedValue": null}, {"BillingServiceId": 2}]
    }));

    assert_eq!(result.normalized_value(0), None);
    assert_eq!(result.normalized_value(1), None);
    assert_eq!(result.normalized_value_for_service(1), None);
    assert_eq!(result.normalized_value_for_service(2), None);
}

#[test]
fn missing_and_mistyped_fields_fall_back_to_defaults() {
    let meter = Meter::from_value(&json!({
        "MeterId": 77,
        "Position": null,
        "CCDValue": "12abc",
        "CalcFactor": "1.5",
        "Order": true,
        "BsDate": ["array"],
    }));

    assert_eq!(meter.meter_id, "77");
    assert_eq!(meter.position, "");
    assert_eq!(meter.value, 12);
    assert!((meter.calc_factor - 1.5).abs() < f64::EPSILON);
    assert_eq!(meter.order, 1);
    assert_eq!(meter.begin_date, "Array");
    assert_eq!(meter.meter_nr, 0);
    assert_eq!(Meter::from_value(&json!(3)), Meter::default());
}

#[test]
fn non_object_list_entries_are_skipped() {
    let comparison = ServiceComparison::from_value(&json!({
        "TotalNow": 5,
        "CurMeters": [1, {"MeterId": "a"}, "x", null],
        "CompMeters": "not a list",
    }));

    assert_eq!(comparison.total_now, 5);
    assert_eq!(comparison.current_meters.len(), 1);
    assert_eq!(comparison.comparison_meters.len(), 0);
}

#[test]
fn consumption_period_requires_parsable_dates() {
    let error = ConsumptionPeriod::from_value(&json!({"CurStart": "01-01-2024"})).unwrap_err();

    assert_eq!(
        error.message(),
        "Failed to parse date ''. Expected format: dd-mm-YYYY."
    );
}

#[test]
fn consumption_period_accepts_unpadded_dates() {
    let period =
        ConsumptionPeriod::from_value(&json!({"CurStart": "1-2-2024", "CurEnd": "29-02-2024"}))
            .unwrap();

    assert_eq!(period.start, date!(2024 - 02 - 01));
    assert_eq!(period.to_value()["CurStart"], "01-02-2024");
}

#[test]
fn customer_without_consumption_is_an_error() {
    assert!(Customer::from_value(&json!({"Cuid": "c"})).is_err());
}

#[test]
fn billing_values_round_trip() {
    let service = BillingService::from_value(
        &json!({"Id": "3", "Description": "Water", "MeterType": "WM", "Unit": "m3"}),
    );
    let period = BillingPeriod::from_value(&json!({"y": 2025, "s": "a", "e": "b", "ta": "12.5"}));

    assert_eq!(service.id, 3);
    assert_eq!(BillingService::from_value(&service.to_value()), service);
    assert!((period.total_amount - 12.5).abs() < f64::EPSILON);
    assert_eq!(BillingPeriod::from_value(&period.to_value()), period);
}

#[test]
fn monthly_values_keep_the_portal_spelling_of_building_average() {
    let service = MonthlyServiceConsumption::from_value(&json!({
        "ServiceId": 1, "TotalConsumption": 8, "BuldingAverage": 36, "HasApproximation": 1
    }));

    assert_eq!(service.building_average, 36);
    assert!(service.has_approximation);
    assert_eq!(service.to_value()["BuldingAverage"], 36);
}

#[test]
fn monthly_years_only_keep_integers() {
    let result = MonthlyConsumptionResult::from_value(
        &json!({"ys": [2026, "2025", 2024], "sh": 2, "hs": 1}),
    );

    assert_eq!(result.years, [2026, 2024]);
    assert!(!result.is_complete());
}

#[test]
fn profile_settings_and_culture_round_trip() {
    let profile = ProfileFactory::make();
    let settings = SettingsFactory::make();

    assert_eq!(Profile::from_value(&profile.to_value()), profile);
    assert_eq!(Settings::from_value(&settings.to_value()), settings);
    assert_eq!(
        Culture::from_value(&json!({"code": "fr-FR", "name": "Francais"})),
        Culture::new("fr-FR", "Francais")
    );
    assert_eq!(
        Culture::new("a", "b").to_value(),
        json!({"code": "a", "name": "b"})
    );
}

#[test]
fn factories_produce_values_that_survive_serialisation() {
    assert_eq!(
        BillingPeriod::from_value(&BillingPeriodFactory::make().to_value()),
        BillingPeriodFactory::make()
    );
    assert_eq!(
        BillingService::from_value(&BillingServiceFactory::make().to_value()),
        BillingServiceFactory::make()
    );
    assert_eq!(
        Meter::from_value(&MeterFactory::make().to_value()),
        MeterFactory::make()
    );
    assert_eq!(
        ServiceComparison::from_value(&ServiceComparisonFactory::make().to_value()),
        ServiceComparisonFactory::make()
    );
    assert_eq!(
        ConsumptionPeriod::from_value(&ConsumptionPeriodFactory::make().to_value()).unwrap(),
        ConsumptionPeriodFactory::make()
    );
    assert_eq!(
        Customer::from_value(&CustomerFactory::make().to_value()).unwrap(),
        CustomerFactory::make()
    );
    assert_eq!(
        UserValuesResult::from_value(&UserValuesResultFactory::make().to_value()).unwrap(),
        UserValuesResultFactory::make()
    );
    assert_eq!(
        ConsumptionAverageResult::from_value(&ConsumptionAverageResultFactory::make().to_value()),
        ConsumptionAverageResultFactory::make()
    );
    assert_eq!(
        ConsumptionValuesResult::from_value(&ConsumptionValuesResultFactory::make().to_value()),
        ConsumptionValuesResultFactory::make()
    );
    assert_eq!(
        MonthlyDeviceConsumption::from_value(&MonthlyDeviceConsumptionFactory::make().to_value()),
        MonthlyDeviceConsumptionFactory::make()
    );
    assert_eq!(
        MonthlyServiceConsumption::from_value(&MonthlyServiceConsumptionFactory::make().to_value()),
        MonthlyServiceConsumptionFactory::make()
    );
    assert_eq!(
        MonthlyConsumption::from_value(&MonthlyConsumptionFactory::make().to_value()),
        MonthlyConsumptionFactory::make()
    );
    assert_eq!(
        MonthlyConsumptionResult::from_value(&MonthlyConsumptionResultFactory::make().to_value()),
        MonthlyConsumptionResultFactory::make()
    );
}

#[test]
fn types_serialise_through_serde_json() {
    let user_values = UserValuesResultFactory::make();
    let text = serde_json::to_string(&user_values).unwrap();

    assert_eq!(
        serde_json::from_str::<UserValuesResult>(&text).unwrap(),
        user_values
    );

    let meter = MeterFactory::make();
    assert_eq!(
        serde_json::from_str::<Meter>(&serde_json::to_string(&meter).unwrap()).unwrap(),
        meter
    );
    assert!(serde_json::from_str::<Customer>(r#"{"Cuid": "c"}"#).is_err());
    assert!(serde_json::from_str::<ConsumptionPeriod>("{}").is_err());
    assert!(serde_json::from_str::<UserValuesResult>(r#"{"Cus": [{}]}"#).is_err());
}

#[test]
fn infallible_types_serialise_through_serde_json() {
    fn round_trip<T>(value: &T) -> T
    where
        T: serde::Serialize + serde::de::DeserializeOwned,
    {
        serde_json::from_str(&serde_json::to_string(value).unwrap()).unwrap()
    }

    assert_eq!(
        round_trip(&BillingPeriodFactory::make()),
        BillingPeriodFactory::make()
    );
    assert_eq!(
        round_trip(&BillingServiceFactory::make()),
        BillingServiceFactory::make()
    );
    assert_eq!(
        round_trip(&ServiceComparisonFactory::make()),
        ServiceComparisonFactory::make()
    );
    assert_eq!(
        round_trip(&ConsumptionAverageResultFactory::make()),
        ConsumptionAverageResultFactory::make()
    );
    assert_eq!(
        round_trip(&ConsumptionValuesResultFactory::make()),
        ConsumptionValuesResultFactory::make()
    );
    assert_eq!(
        round_trip(&MonthlyDeviceConsumptionFactory::make()),
        MonthlyDeviceConsumptionFactory::make()
    );
    assert_eq!(
        round_trip(&MonthlyServiceConsumptionFactory::make()),
        MonthlyServiceConsumptionFactory::make()
    );
    assert_eq!(
        round_trip(&MonthlyConsumptionFactory::make()),
        MonthlyConsumptionFactory::make()
    );
    assert_eq!(
        round_trip(&MonthlyConsumptionResultFactory::make()),
        MonthlyConsumptionResultFactory::make()
    );
    assert_eq!(round_trip(&ProfileFactory::make()), ProfileFactory::make());
    assert_eq!(
        round_trip(&SettingsFactory::make()),
        SettingsFactory::make()
    );
    assert_eq!(round_trip(&Culture::new("a", "b")), Culture::new("a", "b"));
    assert_eq!(
        round_trip(&ConsumptionPeriodFactory::make()),
        ConsumptionPeriodFactory::make()
    );
    assert_eq!(
        round_trip(&CustomerFactory::make()),
        CustomerFactory::make()
    );
}
