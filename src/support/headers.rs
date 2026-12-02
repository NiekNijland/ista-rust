use std::collections::BTreeMap;

use super::{RequestKind, TransportRequest};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DOCUMENT_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const API_ORIGIN: &str = "https://mijn.ista.nl";

/// The single place that decides which headers a request carries.
///
/// mijn.ista.nl answers 401 with an empty body to any request that lacks browser navigation
/// headers (verified 2026-12-02: `Sec-Fetch-Mode` and friends are what matters, a bare
/// `User-Agent` is not enough).
#[derive(Debug, Clone, Copy)]
pub struct BrowserHeaders;

impl BrowserHeaders {
    /// Static constant from the portal's own JavaScript (base64 of a joke string), not a secret.
    pub const API_AUTHORIZATION: &'static str = "Bearer aSB3YW50IGEgdGFzdHkgY29va2ll";

    /// Header that carries the CSRF token of the authenticated page.
    pub const CSRF_HEADER: &'static str = "X-CSRF-TOKEN-ista-NL_TP";

    /// The `User-Agent` sent with every request.
    pub const USER_AGENT: &'static str = USER_AGENT;

    /// Headers for a request, with `overrides` merged over the defaults (names compared case
    /// insensitively).
    #[must_use]
    pub fn for_request(
        request: &TransportRequest,
        overrides: &BTreeMap<String, String>,
    ) -> Vec<(String, String)> {
        let mut headers = vec![
            pair("User-Agent", USER_AGENT),
            pair("Accept-Language", "nl-NL,nl;q=0.9,en-US;q=0.8,en;q=0.7"),
        ];

        match request.kind {
            RequestKind::Navigation | RequestKind::FormSubmission => {
                headers.extend(navigation_headers(request));
            }
            RequestKind::Api => headers.extend(api_headers(request)),
        }

        for (name, value) in overrides {
            set_header(&mut headers, name, value);
        }

        headers
    }
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

pub(crate) fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
    headers.push(pair(name, value));
}

fn navigation_headers(request: &TransportRequest) -> Vec<(String, String)> {
    let mut headers = vec![
        pair("Accept", DOCUMENT_ACCEPT),
        pair("Upgrade-Insecure-Requests", "1"),
        pair("Sec-Fetch-Dest", "document"),
        pair("Sec-Fetch-Mode", "navigate"),
        pair(
            "Sec-Fetch-Site",
            fetch_site(&request.url, request.referer.as_deref()),
        ),
        pair("Sec-Fetch-User", "?1"),
    ];

    if let Some(referer) = &request.referer {
        headers.push(pair("Referer", referer));

        if request.kind == RequestKind::FormSubmission {
            headers.push(pair("Origin", &origin_of(referer)));
        }
    }

    headers
}

fn api_headers(request: &TransportRequest) -> Vec<(String, String)> {
    let mut headers = vec![
        pair("Accept", "application/json, text/plain, */*"),
        pair("Content-Type", "application/json"),
        pair("Authorization", BrowserHeaders::API_AUTHORIZATION),
        pair("Origin", API_ORIGIN),
        pair("Referer", &format!("{API_ORIGIN}/Home")),
        pair("Sec-Fetch-Dest", "empty"),
        pair("Sec-Fetch-Mode", "cors"),
        pair("Sec-Fetch-Site", "same-origin"),
    ];

    if let Some(token) = &request.csrf_token {
        headers.push(pair(BrowserHeaders::CSRF_HEADER, token));
    }

    headers
}

fn fetch_site(url: &str, referer: Option<&str>) -> &'static str {
    match referer {
        None => "none",
        Some(referer) if origin_of(url) == origin_of(referer) => "same-origin",
        Some(_) => "cross-site",
    }
}

fn origin_of(url: &str) -> String {
    reqwest::Url::parse(url).map_or_else(
        |_| String::new(),
        |parsed| parsed.origin().ascii_serialization(),
    )
}
