use std::collections::BTreeMap;

use scraper::{ElementRef, Html, Selector};

/// Attributes of one element: lower-cased names, entity-decoded values.
pub type Attributes = BTreeMap<String, String>;

/// An `<option>` of a `<select>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    /// The `value` attribute, or the label when there is none.
    pub value: String,
    /// The trimmed, entity-decoded text.
    pub label: String,
    /// Whether the `selected` attribute is present.
    pub selected: bool,
}

/// A `<form>` with its inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlForm {
    attributes: Attributes,
    inputs: Vec<Attributes>,
}

impl HtmlForm {
    /// The `id` attribute.
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        self.attributes.get("id").map(String::as_str)
    }

    /// The `action` attribute, `None` when absent or empty.
    #[must_use]
    pub fn action(&self) -> Option<&str> {
        self.attributes
            .get("action")
            .map(String::as_str)
            .filter(|action| !action.is_empty())
    }

    /// True when an input with the given `name` exists.
    #[must_use]
    pub fn has_input_named(&self, name: &str) -> bool {
        self.inputs
            .iter()
            .any(|input| input.get("name").is_some_and(|candidate| candidate == name))
    }

    /// Name/value pairs of the hidden inputs in document order. A later input with the same name
    /// overrides the value but keeps the position of the first.
    #[must_use]
    pub fn hidden_fields(&self) -> Vec<(String, String)> {
        let mut fields: Vec<(String, String)> = Vec::new();

        for input in &self.inputs {
            let is_hidden = input
                .get("type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"));
            let Some(name) = input.get("name").filter(|name| !name.is_empty()) else {
                continue;
            };

            if !is_hidden {
                continue;
            }

            let value = input.get("value").cloned().unwrap_or_default();

            match fields.iter_mut().find(|(existing, _)| existing == name) {
                Some(entry) => entry.1 = value,
                None => fields.push((name.clone(), value)),
            }
        }

        fields
    }
}

/// A parsed HTML document or fragment, read tolerantly: any attribute order, quoting and tag
/// case, entity-decoded values, comments ignored.
#[derive(Debug)]
pub struct HtmlDocument {
    html: Html,
}

impl HtmlDocument {
    /// Parses the HTML. Never fails; garbage in yields an empty document.
    #[must_use]
    pub fn parse(html: &str) -> Self {
        Self {
            html: Html::parse_document(html),
        }
    }

    /// All forms in document order.
    #[must_use]
    pub fn forms(&self) -> Vec<HtmlForm> {
        let (Some(form_selector), Some(input_selector)) = (selector("form"), selector("input"))
        else {
            return Vec::new();
        };

        self.html
            .select(&form_selector)
            .map(|form| HtmlForm {
                attributes: attributes_of(form),
                inputs: form.select(&input_selector).map(attributes_of).collect(),
            })
            .collect()
    }

    /// Attributes of the first input in the document that has the given id or name, wherever it
    /// sits.
    #[must_use]
    pub fn input_by_id_or_name(&self, id_or_name: &str) -> Option<Attributes> {
        let input_selector = selector("input")?;

        self.html
            .select(&input_selector)
            .map(attributes_of)
            .find(|input| {
                input.get("id").is_some_and(|id| id == id_or_name)
                    || input.get("name").is_some_and(|name| name == id_or_name)
            })
    }

    /// Content of the first `<meta name="...">` tag with the given name.
    #[must_use]
    pub fn meta_content(&self, name: &str) -> Option<String> {
        let meta_selector = selector("meta")?;

        self.html
            .select(&meta_selector)
            .map(attributes_of)
            .find(|meta| meta.get("name").is_some_and(|candidate| candidate == name))
            .and_then(|mut meta| meta.remove("content"))
    }

    /// Options of the first `<select>` with the given id or name.
    #[must_use]
    pub fn select_options(&self, id_or_name: &str) -> Vec<SelectOption> {
        let (Some(select_selector), Some(option_selector)) =
            (selector("select"), selector("option"))
        else {
            return Vec::new();
        };

        let Some(select) = self.html.select(&select_selector).find(|select| {
            let attributes = attributes_of(*select);

            attributes.get("id").is_some_and(|id| id == id_or_name)
                || attributes
                    .get("name")
                    .is_some_and(|name| name == id_or_name)
        }) else {
            return Vec::new();
        };

        select
            .select(&option_selector)
            .map(|option| {
                let attributes = attributes_of(option);
                let label = option.text().collect::<String>().trim().to_owned();

                SelectOption {
                    value: attributes
                        .get("value")
                        .cloned()
                        .unwrap_or_else(|| label.clone()),
                    label,
                    selected: attributes.contains_key("selected"),
                }
            })
            .collect()
    }
}

fn selector(css: &str) -> Option<Selector> {
    Selector::parse(css).ok()
}

fn attributes_of(element: ElementRef<'_>) -> Attributes {
    element
        .value()
        .attrs()
        .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_forms_tolerantly() {
        let document = HtmlDocument::parse(
            "<!-- <form id='ghost'></form> --><FORM ID=x ACTION='/a?b=1&amp;c=2'><input value='v' NAME=n TYPE=Hidden><input type=text name=n2></form>",
        );
        let forms = document.forms();

        assert_eq!(forms.len(), 1);
        let form = forms.first().expect("one form");
        assert_eq!(form.id(), Some("x"));
        assert_eq!(form.action(), Some("/a?b=1&c=2"));
        assert_eq!(form.hidden_fields(), vec![("n".to_owned(), "v".to_owned())]);
        assert!(form.has_input_named("n2"));
        assert!(!form.has_input_named("zz"));
    }

    #[test]
    fn later_hidden_input_overrides_the_value_in_place() {
        let document = HtmlDocument::parse(
            "<form><input type=hidden name=a value=1><input type=hidden name=b value=2><input type=hidden name=a value=3><input type=hidden value=4></form>",
        );
        let form = document.forms().remove(0);

        assert_eq!(
            form.hidden_fields(),
            vec![
                ("a".to_owned(), "3".to_owned()),
                ("b".to_owned(), "2".to_owned())
            ]
        );
    }

    #[test]
    fn finds_inputs_meta_and_options() {
        let document = HtmlDocument::parse(
            "<meta content='tok' NAME='csrf-token'><input id=a value=1><input name=b checked><select name=s><option value=x selected>X<option>Y&eacute; </select>",
        );

        assert_eq!(document.meta_content("csrf-token").as_deref(), Some("tok"));
        assert_eq!(document.meta_content("zz"), None);
        assert_eq!(
            document
                .input_by_id_or_name("a")
                .and_then(|a| a.get("value").cloned())
                .as_deref(),
            Some("1")
        );
        assert!(
            document
                .input_by_id_or_name("b")
                .is_some_and(|b| b.contains_key("checked"))
        );
        assert_eq!(document.input_by_id_or_name("zz"), None);

        let options = document.select_options("s");
        assert_eq!(options.len(), 2);
        assert_eq!(options.first().map(|o| o.selected), Some(true));
        assert_eq!(
            options.get(1).map(|o| (o.value.as_str(), o.label.as_str())),
            Some(("Y\u{e9}", "Y\u{e9}"))
        );
        assert_eq!(document.select_options("nope"), Vec::new());
    }
}
