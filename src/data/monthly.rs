use serde_json::{Value, json};

use crate::support::value::Fields;

/// Per-device (room) reading of one month.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthlyDeviceConsumption {
    /// Device id.
    pub id: i64,
    /// Output number.
    pub output: i64,
    /// Article number.
    pub art_nr: i64,
    /// Serial number.
    pub serial_nr: i64,
    /// Start date as sent by the portal.
    pub start_date: String,
    /// Start reading.
    pub start_value: f64,
    /// End date as sent by the portal.
    pub end_date: String,
    /// End reading.
    pub end_value: f64,
    /// Raw value.
    pub raw_value: f64,
    /// Calculated value.
    pub calculated_value: f64,
    /// Consumption value (`CCDValue`).
    pub value: i64,
    /// Program jump date as sent by the portal.
    pub prog_jump: String,
    /// Activation date as sent by the portal.
    pub active: String,
    /// Room description.
    pub room_description: String,
}

impl MonthlyDeviceConsumption {
    /// Hydrates the reading from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            id: fields.int("Id"),
            output: fields.int("Output"),
            art_nr: fields.int("ArtNr"),
            serial_nr: fields.int("SerialNr"),
            start_date: fields.string("SDate"),
            start_value: fields.float("SValue"),
            end_date: fields.string("EDate"),
            end_value: fields.float("EValue"),
            raw_value: fields.float("CValue"),
            calculated_value: fields.float("CCValue"),
            value: fields.int("CCDValue"),
            prog_jump: fields.string("ProgJump"),
            active: fields.string("Active"),
            room_description: fields.string("RoomDescr"),
        }
    }

    /// Serialises the reading to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "Id": self.id,
            "Output": self.output,
            "ArtNr": self.art_nr,
            "SerialNr": self.serial_nr,
            "SDate": self.start_date,
            "SValue": self.start_value,
            "EDate": self.end_date,
            "EValue": self.end_value,
            "CValue": self.raw_value,
            "CCValue": self.calculated_value,
            "CCDValue": self.value,
            "ProgJump": self.prog_jump,
            "Active": self.active,
            "RoomDescr": self.room_description,
        })
    }
}

impl_serde_via_value!(MonthlyDeviceConsumption);

/// Per-service totals of one month.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthlyServiceConsumption {
    /// Service id.
    pub service_id: i64,
    /// Total consumption of the month.
    pub total_consumption: i64,
    /// Building average of the month.
    pub building_average: i64,
    /// Whether the numbers are approximated.
    pub has_approximation: bool,
    /// Per-device readings.
    pub device_consumptions: Vec<MonthlyDeviceConsumption>,
}

impl MonthlyServiceConsumption {
    /// Hydrates the totals from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            service_id: fields.int("ServiceId"),
            total_consumption: fields.int("TotalConsumption"),
            building_average: fields.int("BuldingAverage"),
            has_approximation: fields.boolean("HasApproximation"),
            device_consumptions: fields
                .objects("DeviceConsumptions")
                .into_iter()
                .map(MonthlyDeviceConsumption::from_value)
                .collect(),
        }
    }

    /// Serialises the totals to the portal JSON shape (including the portal's `BuldingAverage`
    /// spelling).
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "ServiceId": self.service_id,
            "TotalConsumption": self.total_consumption,
            "BuldingAverage": self.building_average,
            "HasApproximation": self.has_approximation,
            "DeviceConsumptions": self
                .device_consumptions
                .iter()
                .map(MonthlyDeviceConsumption::to_value)
                .collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_value!(MonthlyServiceConsumption);

/// Consumption of one calendar month.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthlyConsumption {
    /// Year.
    pub year: i64,
    /// Month, 1 to 12.
    pub month: i64,
    /// Average temperature.
    pub average_temperature: f64,
    /// Opaque month token.
    pub cu_token: String,
    /// Per-service totals.
    pub service_consumptions: Vec<MonthlyServiceConsumption>,
}

impl MonthlyConsumption {
    /// Hydrates the month from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            year: fields.int("y"),
            month: fields.int("m"),
            average_temperature: fields.float("at"),
            cu_token: fields.string("CuToken"),
            service_consumptions: fields
                .objects("ServiceConsumptions")
                .into_iter()
                .map(MonthlyServiceConsumption::from_value)
                .collect(),
        }
    }

    /// Serialises the month to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "y": self.year,
            "m": self.month,
            "at": self.average_temperature,
            "CuToken": self.cu_token,
            "ServiceConsumptions": self
                .service_consumptions
                .iter()
                .map(MonthlyServiceConsumption::to_value)
                .collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_value!(MonthlyConsumption);

/// Month-by-month consumption history.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthlyConsumptionResult {
    /// Customer id.
    pub cuid: String,
    /// Start of the history as sent by the portal.
    pub start_date: String,
    /// End of the history as sent by the portal.
    pub end_date: String,
    /// Number of months the portal intends to show (`sh`).
    pub show_months: i64,
    /// Number of months delivered so far (`hs`).
    pub has_months: i64,
    /// Years covered.
    pub years: Vec<i64>,
    /// The months.
    pub months: Vec<MonthlyConsumption>,
}

impl MonthlyConsumptionResult {
    /// Hydrates the history from the portal JSON.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            cuid: fields.string("cuid"),
            start_date: fields.string("sd"),
            end_date: fields.string("ed"),
            show_months: fields.int("sh"),
            has_months: fields.int("hs"),
            years: fields.ints("ys"),
            months: fields
                .objects("mc")
                .into_iter()
                .map(MonthlyConsumption::from_value)
                .collect(),
        }
    }

    /// Serialises the history to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "cuid": self.cuid,
            "sd": self.start_date,
            "ed": self.end_date,
            "sh": self.show_months,
            "hs": self.has_months,
            "ys": self.years,
            "mc": self.months.iter().map(MonthlyConsumption::to_value).collect::<Vec<_>>(),
        })
    }

    /// True when the server delivered all months it intends to show.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.has_months >= self.show_months
    }
}

impl_serde_via_value!(MonthlyConsumptionResult);
