use serde_json::{Value, json};

use crate::support::value::Fields;

/// A single meter reading with all technical fields.
#[derive(Debug, Clone, PartialEq, Default)]
#[expect(
    clippy::struct_field_names,
    reason = "fields mirror the wire format of the portal"
)]
pub struct Meter {
    /// Meter id.
    pub meter_id: String,
    /// Position (room) of the meter.
    pub position: String,
    /// Consumption value (`CCDValue`).
    pub value: i64,
    /// Meter number.
    pub meter_nr: i64,
    /// Article number.
    pub art_nr: i64,
    /// Calculation factor.
    pub calc_factor: f64,
    /// Reduction.
    pub reduction: i64,
    /// Begin reading.
    pub begin_value: i64,
    /// End reading.
    pub end_value: i64,
    /// Raw value (`CValue`).
    pub raw_value: i64,
    /// Calculated value (`CCValue`).
    pub calculated_value: i64,
    /// Begin date as sent by the portal.
    pub begin_date: String,
    /// End date as sent by the portal.
    pub end_date: String,
    /// Service id.
    pub service_id: i64,
    /// Billing period id.
    pub billing_period_id: i64,
    /// Radiator number.
    pub radiator_number: i64,
    /// Order.
    pub order: i64,
    /// Transfer loss.
    pub transfer_loss: i64,
    /// Multiplier.
    pub multiply: i64,
    /// Decimal positions.
    pub decimal_positions: i64,
    /// Estimated start value (`SValR`).
    pub estimated_start_value: i64,
    /// Estimated end value (`EvalR`).
    pub estimated_end_value: i64,
}

impl Meter {
    /// Hydrates the meter from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            meter_id: fields.string("MeterId"),
            position: fields.string("Position"),
            value: fields.int("CCDValue"),
            meter_nr: fields.int("MeterNr"),
            art_nr: fields.int("ArtNr"),
            calc_factor: fields.float("CalcFactor"),
            reduction: fields.int("Reduction"),
            begin_value: fields.int("BeginValue"),
            end_value: fields.int("EndValue"),
            raw_value: fields.int("CValue"),
            calculated_value: fields.int("CCValue"),
            begin_date: fields.string("BsDate"),
            end_date: fields.string("EsDate"),
            service_id: fields.int("serviceId"),
            billing_period_id: fields.int("BillingPeriodId"),
            radiator_number: fields.int("RadNr"),
            order: fields.int("Order"),
            transfer_loss: fields.int("TransferLoss"),
            multiply: fields.int("Multiply"),
            decimal_positions: fields.int("DecPos"),
            estimated_start_value: fields.int("SValR"),
            estimated_end_value: fields.int("EvalR"),
        }
    }

    /// Serialises the meter to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "MeterId": self.meter_id,
            "serviceId": self.service_id,
            "BillingPeriodId": self.billing_period_id,
            "RadNr": self.radiator_number,
            "Order": self.order,
            "Position": self.position,
            "ArtNr": self.art_nr,
            "MeterNr": self.meter_nr,
            "TransferLoss": self.transfer_loss,
            "Multiply": self.multiply,
            "Reduction": self.reduction,
            "CalcFactor": self.calc_factor,
            "BsDate": self.begin_date,
            "BeginValue": self.begin_value,
            "EsDate": self.end_date,
            "EndValue": self.end_value,
            "CValue": self.raw_value,
            "CCValue": self.calculated_value,
            "CCDValue": self.value,
            "DecPos": self.decimal_positions,
            "SValR": self.estimated_start_value,
            "EvalR": self.estimated_end_value,
        })
    }
}

impl_serde_via_value!(Meter);

/// Current versus previous year totals for one service type.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServiceComparison {
    /// Total of the current period.
    pub total_now: i64,
    /// Total of the comparison period up to the same moment.
    pub total_previous: i64,
    /// Service id.
    pub id: i64,
    /// Decimal positions.
    pub decimal_positions: i64,
    /// Difference in percent.
    pub total_diff_percent: i64,
    /// Total of the whole comparison period.
    pub total_whole_previous: i64,
    /// Meters of the current period.
    pub current_meters: Vec<Meter>,
    /// Meters of the comparison period.
    pub comparison_meters: Vec<Meter>,
}

impl ServiceComparison {
    /// Hydrates the comparison from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            total_now: fields.int("TotalNow"),
            total_previous: fields.int("TotalPrevious"),
            id: fields.int("Id"),
            decimal_positions: fields.int("DecPos"),
            total_diff_percent: fields.int("TotalDiffperc"),
            total_whole_previous: fields.int("TotalWholePrevious"),
            current_meters: fields
                .objects("CurMeters")
                .into_iter()
                .map(Meter::from_value)
                .collect(),
            comparison_meters: fields
                .objects("CompMeters")
                .into_iter()
                .map(Meter::from_value)
                .collect(),
        }
    }

    /// Serialises the comparison to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "Id": self.id,
            "DecPos": self.decimal_positions,
            "TotalNow": self.total_now,
            "TotalPrevious": self.total_previous,
            "TotalDiffperc": self.total_diff_percent,
            "TotalWholePrevious": self.total_whole_previous,
            "CurMeters": self.current_meters.iter().map(Meter::to_value).collect::<Vec<_>>(),
            "CompMeters": self.comparison_meters.iter().map(Meter::to_value).collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_value!(ServiceComparison);
