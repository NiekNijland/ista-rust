use serde_json::{Value, json};

use crate::support::value::Fields;

/// Read-only account profile as shown in the "Profiel" dialog of the portal. The password is
/// never exposed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    /// Given name.
    pub given_name: String,
    /// Family name.
    pub family_name: String,
    /// Username.
    pub username: String,
    /// E-mail address.
    pub email: String,
    /// Phone number.
    pub phone: String,
    /// Previous visit as shown by the portal.
    pub previous_visit: String,
    /// Last account change as shown by the portal.
    pub account_last_changed: String,
    /// Whether multi-factor authentication is switched on.
    pub multi_factor_enabled: bool,
}

impl Profile {
    /// Hydrates the profile from its JSON representation.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            given_name: fields.string("givenName"),
            family_name: fields.string("familyName"),
            username: fields.string("username"),
            email: fields.string("email"),
            phone: fields.string("phone"),
            previous_visit: fields.string("previousVisit"),
            account_last_changed: fields.string("accountLastChanged"),
            multi_factor_enabled: fields.boolean("multiFactorEnabled"),
        }
    }

    /// Serialises the profile to JSON.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "givenName": self.given_name,
            "familyName": self.family_name,
            "username": self.username,
            "email": self.email,
            "phone": self.phone,
            "previousVisit": self.previous_visit,
            "accountLastChanged": self.account_last_changed,
            "multiFactorEnabled": self.multi_factor_enabled,
        })
    }
}

impl_serde_via_value!(Profile);

/// A display language (culture) of the portal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Culture {
    /// Culture code, for example `nl-NL`.
    pub code: String,
    /// Display name.
    pub name: String,
}

impl Culture {
    /// Creates a culture.
    #[must_use]
    pub fn new<S: Into<String>, T: Into<String>>(code: S, name: T) -> Self {
        Self {
            code: code.into(),
            name: name.into(),
        }
    }

    /// Hydrates the culture from its JSON representation.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            code: fields.string("code"),
            name: fields.string("name"),
        }
    }

    /// Serialises the culture to JSON.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({"code": self.code, "name": self.name})
    }
}

impl_serde_via_value!(Culture);

/// Server-side settings of the portal: the display language (culture). Theme and the "explain
/// consumption" toggle live in the browser only and are not part of the API.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// The selected culture code.
    pub culture: String,
    /// The available cultures.
    pub available_cultures: Vec<Culture>,
}

impl Settings {
    /// Hydrates the settings from their JSON representation.
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let fields = Fields::of(value);

        Self {
            culture: fields.string("culture"),
            available_cultures: fields
                .objects("availableCultures")
                .into_iter()
                .map(Culture::from_value)
                .collect(),
        }
    }

    /// Serialises the settings to JSON.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "culture": self.culture,
            "availableCultures": self.available_cultures.iter().map(Culture::to_value).collect::<Vec<_>>(),
        })
    }
}

impl_serde_via_value!(Settings);
