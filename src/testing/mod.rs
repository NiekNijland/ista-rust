//! Test doubles and factories for code that depends on this crate.
//!
//! Available with the `testing` cargo feature.

mod factories;
mod fake_clock;
mod fake_ista;
mod fake_transport;

pub use factories::{
    BillingPeriodFactory, BillingServiceFactory, ConsumptionAverageResultFactory,
    ConsumptionPeriodFactory, ConsumptionValuesResultFactory, CustomerFactory, MeterFactory,
    MonthlyConsumptionFactory, MonthlyConsumptionResultFactory, MonthlyDeviceConsumptionFactory,
    MonthlyServiceConsumptionFactory, ProfileFactory, ServiceComparisonFactory, SettingsFactory,
    UserValuesResultFactory,
};
pub use fake_clock::FakeClock;
pub use fake_ista::{FakeIsta, RecordedArgument, RecordedCall};
pub use fake_transport::FakeTransport;
