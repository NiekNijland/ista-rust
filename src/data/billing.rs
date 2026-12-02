use serde_json::{Value, json};

use crate::support::value::Fields;

/// Definition of a billing service, for example heating or hot water.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BillingService {
    /// Service id.
    pub id: i64,
    /// Human readable description.
    pub description: String,
    /// Meter type, for example `HKV`.
    pub meter_type: String,
    /// Unit of the readings.
    pub unit: String,
}

impl BillingService {
    /// Hydrates the service from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            id: fields.int("Id"),
            description: fields.string("Description"),
            meter_type: fields.string("MeterType"),
            unit: fields.string("Unit"),
        }
    }

    /// Serialises the service to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "Id": self.id,
            "Description": self.description,
            "MeterType": self.meter_type,
            "Unit": self.unit,
        })
    }
}

impl_serde_via_value!(BillingService);

/// A billing year with its start and end.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BillingPeriod {
    /// Billing year.
    pub year: i64,
    /// Start as sent by the portal (ISO datetime).
    pub start: String,
    /// End as sent by the portal (ISO datetime).
    pub end: String,
    /// Total amount of the period.
    pub total_amount: f64,
}

impl BillingPeriod {
    /// Hydrates the period from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            year: fields.int("y"),
            start: fields.string("s"),
            end: fields.string("e"),
            total_amount: fields.float("ta"),
        }
    }

    /// Serialises the period to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "y": self.year,
            "s": self.start,
            "e": self.end,
            "ta": self.total_amount,
        })
    }
}

impl_serde_via_value!(BillingPeriod);
