//! Typed values returned by the portal.
//!
//! Every type offers `from_value` (hydration from the portal JSON, with PHP style casting so
//! missing or oddly typed fields fall back to defaults) and `to_value` (the same JSON shape, used
//! for caching). The types also implement `serde::Serialize` and `serde::Deserialize` through
//! that representation.

mod billing;
mod consumption;
mod meter;
mod monthly;
mod profile;
mod user_values;

pub use billing::{BillingPeriod, BillingService};
pub use consumption::{ConsumptionAverageResult, ConsumptionValuesResult};
pub use meter::{Meter, ServiceComparison};
pub use monthly::{
    MonthlyConsumption, MonthlyConsumptionResult, MonthlyDeviceConsumption,
    MonthlyServiceConsumption,
};
pub use profile::{Culture, Profile, Settings};
pub use user_values::{ConsumptionPeriod, Customer, UserValuesResult};
