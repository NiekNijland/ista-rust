use crate::data::{
    BillingPeriod, BillingService, ConsumptionAverageResult, ConsumptionPeriod,
    ConsumptionValuesResult, Culture, Customer, Meter, MonthlyConsumption,
    MonthlyConsumptionResult, MonthlyDeviceConsumption, MonthlyServiceConsumption, Profile,
    ServiceComparison, Settings, UserValuesResult,
};
use serde_json::json;
use time::{Date, Month};

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap_or(Date::MIN)
}

/// Builds [`BillingPeriod`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct BillingPeriodFactory;

impl BillingPeriodFactory {
    /// A billing period for 2024.
    #[must_use]
    pub fn make() -> BillingPeriod {
        BillingPeriod {
            year: 2024,
            start: "01-01-2024".to_owned(),
            end: "31-12-2024".to_owned(),
            total_amount: 1250.50,
        }
    }
}

/// Builds [`BillingService`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct BillingServiceFactory;

impl BillingServiceFactory {
    /// A heating billing service.
    #[must_use]
    pub fn make() -> BillingService {
        BillingService {
            id: 1,
            description: "Heating".to_owned(),
            meter_type: "HKV".to_owned(),
            unit: "Units".to_owned(),
        }
    }
}

/// Builds [`Meter`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct MeterFactory;

impl MeterFactory {
    /// A living room meter.
    #[must_use]
    pub fn make() -> Meter {
        Meter {
            meter_id: "MTR-001".to_owned(),
            position: "Living Room".to_owned(),
            value: 150,
            meter_nr: 12345,
            art_nr: 11490,
            calc_factor: 1.2,
            reduction: 0,
            begin_value: 100,
            end_value: 250,
            raw_value: 148,
            calculated_value: 150,
            begin_date: "01-01-2024".to_owned(),
            end_date: "31-12-2024".to_owned(),
            service_id: 1,
            billing_period_id: 2024,
            radiator_number: 1,
            order: 1,
            transfer_loss: 0,
            multiply: 1,
            decimal_positions: 0,
            estimated_start_value: 0,
            estimated_end_value: 0,
        }
    }
}

/// Builds [`ServiceComparison`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct ServiceComparisonFactory;

impl ServiceComparisonFactory {
    /// A heating comparison with two meters per period.
    #[must_use]
    pub fn make() -> ServiceComparison {
        ServiceComparison {
            total_now: 250,
            total_previous: 230,
            id: 1,
            decimal_positions: 0,
            total_diff_percent: 8,
            total_whole_previous: 280,
            current_meters: vec![
                Meter {
                    meter_id: "MTR-001".to_owned(),
                    position: "Living Room".to_owned(),
                    value: 150,
                    ..MeterFactory::make()
                },
                Meter {
                    meter_id: "MTR-002".to_owned(),
                    position: "Bedroom".to_owned(),
                    value: 100,
                    ..MeterFactory::make()
                },
            ],
            comparison_meters: vec![
                Meter {
                    meter_id: "MTR-001".to_owned(),
                    position: "Living Room".to_owned(),
                    value: 140,
                    ..MeterFactory::make()
                },
                Meter {
                    meter_id: "MTR-002".to_owned(),
                    position: "Bedroom".to_owned(),
                    value: 90,
                    ..MeterFactory::make()
                },
            ],
        }
    }
}

/// Builds [`ConsumptionPeriod`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct ConsumptionPeriodFactory;

impl ConsumptionPeriodFactory {
    /// The 2024 period with one service.
    #[must_use]
    pub fn make() -> ConsumptionPeriod {
        ConsumptionPeriod {
            start: date(2024, Month::January, 1),
            end: date(2024, Month::December, 31),
            services: vec![ServiceComparisonFactory::make()],
            comp_start: "01-01-2023".to_owned(),
            comp_end: "31-12-2023".to_owned(),
            cur_average_temp: 10.5,
            comp_average_temp: 9.8,
            billing_services: vec![BillingServiceFactory::make()],
            billing_periods: vec![BillingPeriodFactory::make()],
        }
    }
}

/// Builds [`Customer`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct CustomerFactory;

impl CustomerFactory {
    /// A customer with a fictional address.
    #[must_use]
    pub fn make() -> Customer {
        Customer {
            cuid: "CUST-12345".to_owned(),
            consumption: ConsumptionPeriodFactory::make(),
            address: "Teststraat 42".to_owned(),
            zip: "1234 AB".to_owned(),
            city: "Amsterdam".to_owned(),
            date_start: "01-01-2020".to_owned(),
        }
    }
}

/// Builds [`UserValuesResult`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct UserValuesResultFactory;

impl UserValuesResultFactory {
    /// A result with one customer.
    #[must_use]
    pub fn make() -> UserValuesResult {
        UserValuesResult {
            customers: vec![CustomerFactory::make()],
            display_name: "John Doe".to_owned(),
            user_key: String::new(),
        }
    }
}

/// Builds [`ConsumptionAverageResult`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct ConsumptionAverageResultFactory;

impl ConsumptionAverageResultFactory {
    /// Averages for two services.
    #[must_use]
    pub fn make() -> ConsumptionAverageResult {
        let entries = json!([
            {"BillingServiceId": 901, "NormalizedValue": 116.732, "DecPos": 3},
            {"BillingServiceId": 1, "NormalizedValue": 915, "DecPos": 0},
        ]);

        ConsumptionAverageResult {
            averages: entries
                .as_array()
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| entry.as_object().cloned())
                        .collect()
                })
                .unwrap_or_default(),
            cur_start: "01-01-2024".to_owned(),
            cur_end: "31-12-2024".to_owned(),
        }
    }
}

/// Builds [`ConsumptionValuesResult`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct ConsumptionValuesResultFactory;

impl ConsumptionValuesResultFactory {
    /// The 2025 consumption with one service.
    #[must_use]
    pub fn make() -> ConsumptionValuesResult {
        ConsumptionValuesResult {
            cur_start: "01-01-2025".to_owned(),
            cur_end: "31-12-2025".to_owned(),
            services: vec![ServiceComparisonFactory::make()],
        }
    }
}

/// Builds [`MonthlyDeviceConsumption`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyDeviceConsumptionFactory;

impl MonthlyDeviceConsumptionFactory {
    /// A hallway device reading.
    #[must_use]
    pub fn make() -> MonthlyDeviceConsumption {
        MonthlyDeviceConsumption {
            id: 1_789_316,
            output: 1,
            art_nr: 11490,
            serial_nr: 918_564_311,
            start_date: "2026-03-01T00:00:00".to_owned(),
            start_value: 0.0,
            end_date: "2026-03-07T00:00:00".to_owned(),
            end_value: 8.0,
            raw_value: 8.0,
            calculated_value: 8.0,
            value: 8,
            prog_jump: "9998-12-31T00:00:00".to_owned(),
            active: "2020-03-02T00:00:00".to_owned(),
            room_description: "Hal".to_owned(),
        }
    }
}

/// Builds [`MonthlyServiceConsumption`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyServiceConsumptionFactory;

impl MonthlyServiceConsumptionFactory {
    /// Totals with one device.
    #[must_use]
    pub fn make() -> MonthlyServiceConsumption {
        MonthlyServiceConsumption {
            service_id: 1,
            total_consumption: 8,
            building_average: 36,
            has_approximation: false,
            device_consumptions: vec![MonthlyDeviceConsumptionFactory::make()],
        }
    }
}

/// Builds [`MonthlyConsumption`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyConsumptionFactory;

impl MonthlyConsumptionFactory {
    /// March 2026 with one service.
    #[must_use]
    pub fn make() -> MonthlyConsumption {
        MonthlyConsumption {
            year: 2026,
            month: 3,
            average_temperature: 8.9,
            cu_token: "token-2026-03".to_owned(),
            service_consumptions: vec![MonthlyServiceConsumptionFactory::make()],
        }
    }
}

/// Builds [`MonthlyConsumptionResult`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyConsumptionResultFactory;

impl MonthlyConsumptionResultFactory {
    /// A complete history with one month.
    #[must_use]
    pub fn make() -> MonthlyConsumptionResult {
        MonthlyConsumptionResult {
            cuid: "CUST-12345".to_owned(),
            start_date: "2023-04-26T00:00:00".to_owned(),
            end_date: "2026-03-07T00:00:00".to_owned(),
            show_months: 36,
            has_months: 36,
            years: vec![2026, 2025, 2024],
            months: vec![MonthlyConsumptionFactory::make()],
        }
    }
}

/// Builds [`Profile`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct ProfileFactory;

impl ProfileFactory {
    /// A fictional profile.
    #[must_use]
    pub fn make() -> Profile {
        Profile {
            given_name: "Jan".to_owned(),
            family_name: "Jansen".to_owned(),
            username: "jan.jansen".to_owned(),
            email: "jan.jansen@example.invalid".to_owned(),
            phone: "0612345678".to_owned(),
            previous_visit: "01-01-2026 12:00".to_owned(),
            account_last_changed: "01-01-2025 12:00".to_owned(),
            multi_factor_enabled: false,
        }
    }
}

/// Builds [`Settings`] values for tests; adjust fields with struct update syntax.
#[derive(Debug, Clone, Copy)]
pub struct SettingsFactory;

impl SettingsFactory {
    /// Dutch settings with two cultures.
    #[must_use]
    pub fn make() -> Settings {
        Settings {
            culture: "nl-NL".to_owned(),
            available_cultures: vec![
                Culture::new("nl-NL", "Nederlands (Nederland) (nl-NL)"),
                Culture::new("en-US", "English (United States) (en-US)"),
            ],
        }
    }
}
