use serde_json::{Value, json};

use super::meter::ServiceComparison;
use crate::support::value::{Fields, Obj, cast_float, cast_int};

/// Normalised building averages ("gebouw gemiddelde").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConsumptionAverageResult {
    /// Raw average entries as sent by the portal.
    pub averages: Vec<Obj>,
    /// Start of the period as sent by the portal.
    pub cur_start: String,
    /// End of the period as sent by the portal.
    pub cur_end: String,
}

impl ConsumptionAverageResult {
    /// Hydrates the result from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            averages: fields.object_maps("Averages"),
            cur_start: fields.string("CurStart"),
            cur_end: fields.string("CurEnd"),
        }
    }

    /// Serialises the result to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "CurStart": self.cur_start,
            "CurEnd": self.cur_end,
            "Averages": self.averages,
        })
    }

    /// The normalised building average at `index` (the portal usually puts the relevant value at
    /// index 1), or `None` when there is no such entry or it has no `NormalizedValue`.
    #[must_use]
    pub fn normalized_value(&self, index: usize) -> Option<i64> {
        self.averages
            .get(index)?
            .get("NormalizedValue")
            .filter(|value| !value.is_null())
            .map(|value| cast_int(Some(value)))
    }

    /// The normalised building average of one billing service
    /// (see `ConsumptionPeriod::billing_services`), when present.
    #[must_use]
    pub fn normalized_value_for_service(&self, billing_service_id: i64) -> Option<f64> {
        self.averages.iter().find_map(|entry| {
            let matches = cast_int(entry.get("BillingServiceId")) == billing_service_id;
            let value = entry
                .get("NormalizedValue")
                .filter(|value| !value.is_null());

            value
                .filter(|_| matches)
                .map(|value| cast_float(Some(value)))
        })
    }
}

impl_serde_via_value!(ConsumptionAverageResult);

/// Consumption of one billing period.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConsumptionValuesResult {
    /// Start of the period as sent by the portal.
    pub cur_start: String,
    /// End of the period as sent by the portal.
    pub cur_end: String,
    /// Services with their meters.
    pub services: Vec<ServiceComparison>,
}

impl ConsumptionValuesResult {
    /// Hydrates the result from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            cur_start: fields.string("CurStart"),
            cur_end: fields.string("CurEnd"),
            services: fields
                .objects("ServicesComp")
                .into_iter()
                .map(ServiceComparison::from_value)
                .collect(),
        }
    }

    /// Serialises the result to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "CurStart": self.cur_start,
            "CurEnd": self.cur_end,
            "ServicesComp": self.services.iter().map(ServiceComparison::to_value).collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_value!(ConsumptionValuesResult);
