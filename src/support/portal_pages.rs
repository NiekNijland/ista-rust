use super::html::HtmlDocument;
use crate::data::{Culture, Profile, Settings};
use crate::error::{Error, Result};

/// Readers for the HTML fragments and pages of the portal that have no JSON API.
#[derive(Debug, Clone, Copy)]
pub struct PortalPages;

impl PortalPages {
    /// Reads the profile fragment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Client`] when the profile fields are not in the HTML.
    pub fn profile(html: &str) -> Result<Profile> {
        let document = HtmlDocument::parse(html);
        let value = |id: &str| {
            document
                .input_by_id_or_name(id)
                .and_then(|input| input.get("value").cloned())
                .unwrap_or_default()
        };

        if document.input_by_id_or_name("GivenName").is_none()
            && document.input_by_id_or_name("UserName").is_none()
        {
            return Err(Error::client(
                "Profile fields not found in the response. The HTML structure of mijn.ista.nl may have changed.",
            ));
        }

        Ok(Profile {
            given_name: value("GivenName"),
            family_name: value("FamilyName"),
            username: value("UserName"),
            email: value("umail"),
            phone: value("utel"),
            previous_visit: value("PreviousVisit"),
            account_last_changed: value("AccountLastChanged"),
            multi_factor_enabled: document
                .input_by_id_or_name("SwitchMFA")
                .is_some_and(|input| input.contains_key("checked")),
        })
    }

    /// Reads the settings page.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Client`] when the culture selector is not in the HTML.
    pub fn settings(html: &str) -> Result<Settings> {
        let options = HtmlDocument::parse(html).select_options("selectedCulture");

        if options.is_empty() {
            return Err(Error::client(
                "Culture selector not found in the response. The HTML structure of mijn.ista.nl may have changed.",
            ));
        }

        let culture = options
            .iter()
            .rfind(|option| option.selected)
            .map(|option| option.value.clone())
            .unwrap_or_default();

        Ok(Settings {
            culture,
            available_cultures: options
                .into_iter()
                .map(|option| Culture::new(option.value, option.label))
                .collect(),
        })
    }
}
