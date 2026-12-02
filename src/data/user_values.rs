use serde_json::{Value, json};
use time::Date;
use time::macros::format_description;

use super::billing::{BillingPeriod, BillingService};
use super::meter::ServiceComparison;
use crate::error::{Error, Result};
use crate::support::value::Fields;

const DAY_FIRST: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day padding:none]-[month padding:none]-[year]");
const DAY_FIRST_PADDED: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]-[month]-[year]");

/// A billing period of a dwelling with its services, meters and temperatures.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumptionPeriod {
    /// Start of the current period.
    pub start: Date,
    /// End of the current period.
    pub end: Date,
    /// Services with their meters.
    pub services: Vec<ServiceComparison>,
    /// Start of the comparison period as sent by the portal.
    pub comp_start: String,
    /// End of the comparison period as sent by the portal.
    pub comp_end: String,
    /// Average temperature of the current period.
    pub cur_average_temp: f64,
    /// Average temperature of the comparison period.
    pub comp_average_temp: f64,
    /// Billing service definitions.
    pub billing_services: Vec<BillingService>,
    /// Billing periods.
    pub billing_periods: Vec<BillingPeriod>,
}

impl ConsumptionPeriod {
    /// Hydrates the period from the portal JSON.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Client`] when `CurStart` or `CurEnd` is not a `dd-mm-yyyy` date.
    pub fn from_value(value: &Value) -> Result<Self> {
        let fields = Fields::of(value);

        Ok(Self {
            start: parse_date(&fields.string("CurStart"))?,
            end: parse_date(&fields.string("CurEnd"))?,
            services: fields
                .objects("ServicesComp")
                .into_iter()
                .map(ServiceComparison::from_value)
                .collect(),
            comp_start: fields.string("CompStart"),
            comp_end: fields.string("CompEnd"),
            cur_average_temp: fields.float("CurAverageTemp"),
            comp_average_temp: fields.float("CompAverageTemp"),
            billing_services: fields
                .objects("Billingservices")
                .into_iter()
                .map(BillingService::from_value)
                .collect(),
            billing_periods: fields
                .objects("BillingPeriods")
                .into_iter()
                .map(BillingPeriod::from_value)
                .collect(),
        })
    }

    /// Serialises the period to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "CurStart": format_date(self.start),
            "CurEnd": format_date(self.end),
            "CompStart": self.comp_start,
            "CompEnd": self.comp_end,
            "CurAverageTemp": self.cur_average_temp,
            "CompAverageTemp": self.comp_average_temp,
            "Billingservices": self.billing_services.iter().map(BillingService::to_value).collect::<Vec<_>>(),
            "BillingPeriods": self.billing_periods.iter().map(BillingPeriod::to_value).collect::<Vec<_>>(),
            "ServicesComp": self.services.iter().map(ServiceComparison::to_value).collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_try_value!(ConsumptionPeriod);

fn parse_date(text: &str) -> Result<Date> {
    Date::parse(text, DAY_FIRST).map_err(|_error| {
        Error::client(format!(
            "Failed to parse date '{text}'. Expected format: dd-mm-YYYY."
        ))
    })
}

fn format_date(date: Date) -> String {
    date.format(DAY_FIRST_PADDED).unwrap_or_default()
}

/// A customer (dwelling) with address and consumption data.
#[derive(Debug, Clone, PartialEq)]
pub struct Customer {
    /// Customer id.
    pub cuid: String,
    /// Current consumption period.
    pub consumption: ConsumptionPeriod,
    /// Street address (the portal spells the key `Adress`).
    pub address: String,
    /// Postcode.
    pub zip: String,
    /// City.
    pub city: String,
    /// Start date as sent by the portal.
    pub date_start: String,
}

impl Customer {
    /// Hydrates the customer from the portal JSON.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Client`] when the consumption period has unparsable dates.
    pub fn from_value(value: &Value) -> Result<Self> {
        let fields = Fields::of(value);
        let consumption = value
            .get("curConsumption")
            .filter(|consumption| !consumption.is_null());

        Ok(Self {
            cuid: fields.string("Cuid"),
            consumption: ConsumptionPeriod::from_value(consumption.unwrap_or(&Value::Null))?,
            address: fields.string("Adress"),
            zip: fields.string("Zip"),
            city: fields.string("City"),
            date_start: fields.string("DateStart"),
        })
    }

    /// Serialises the customer to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "Cuid": self.cuid,
            "Adress": self.address,
            "Zip": self.zip,
            "City": self.city,
            "DateStart": self.date_start,
            "curConsumption": self.consumption.to_value(),
        })
    }
}

impl_serde_via_try_value!(Customer);

/// Top-level `UserValues` response.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserValuesResult {
    /// The customers (dwellings) of the account.
    pub customers: Vec<Customer>,
    /// Display name of the account.
    pub display_name: String,
    /// User key.
    pub user_key: String,
}

impl UserValuesResult {
    /// Hydrates the result from the portal JSON.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Client`] when a customer has unparsable dates.
    pub fn from_value(value: &Value) -> Result<Self> {
        let fields = Fields::of(value);

        Ok(Self {
            customers: fields
                .objects("Cus")
                .into_iter()
                .map(Customer::from_value)
                .collect::<Result<Vec<_>>>()?,
            display_name: fields.string("DisplayName"),
            user_key: fields.string("UserKey"),
        })
    }

    /// Serialises the result to the portal JSON shape.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "DisplayName": self.display_name,
            "UserKey": self.user_key,
            "Cus": self.customers.iter().map(Customer::to_value).collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_try_value!(UserValuesResult);
