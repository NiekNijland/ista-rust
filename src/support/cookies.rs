use serde_json::{Map, Value, json};

use super::http_date::parse_http_date;
use super::value::int_to_float;

type HostCookies = (String, Vec<Cookie>);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cookie {
    name: String,
    value: String,
    path: String,
}

/// Minimal per-host cookie jar. mijn.ista.nl and login.ista.com each keep their own cookies and
/// must not see each other's. Its `Debug` output hides the cookies.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct CookieStore {
    hosts: Vec<HostCookies>,
}

impl std::fmt::Debug for CookieStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CookieStore")
            .field("hosts", &self.hosts.len())
            .finish()
    }
}

impl CookieStore {
    /// Creates an empty jar.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores the cookies of the `Set-Cookie` headers of a response to `url`. A cookie with an
    /// empty value, `Max-Age <= 0` or an `Expires` in the past removes the cookie.
    pub fn capture(&mut self, url: &str, set_cookie_headers: &[&str], now: f64) {
        let host = host_of(url);

        if host.is_empty() {
            return;
        }

        for header in set_cookie_headers {
            if let Some(parsed) = ParsedCookie::parse(header, now) {
                self.apply(&host, parsed);
            }
        }
    }

    fn apply(&mut self, host: &str, parsed: ParsedCookie<'_>) {
        let position = self.hosts.iter().position(|(existing, _)| existing == host);

        if parsed.remove {
            if let Some((_, cookies)) = position.and_then(|index| self.hosts.get_mut(index)) {
                cookies.retain(|cookie| cookie.name != parsed.name);
            }

            return;
        }

        let name = parsed.name;
        let cookie = Cookie {
            name: name.to_owned(),
            value: parsed.value.to_owned(),
            path: parsed.path,
        };

        let Some(index) = position else {
            self.hosts.push((host.to_owned(), vec![cookie]));
            return;
        };

        let Some((_, cookies)) = self.hosts.get_mut(index) else {
            return;
        };

        match cookies.iter_mut().find(|existing| existing.name == name) {
            Some(existing) => *existing = cookie,
            None => cookies.push(cookie),
        }
    }

    /// The `Cookie` header value for a request to `url`: the cookies of that host whose path
    /// matches, most specific path first.
    #[must_use]
    pub fn header_for(&self, url: &str) -> Option<String> {
        let host = host_of(url);
        let request_path = reqwest::Url::parse(url)
            .map(|parsed| parsed.path().to_owned())
            .ok()
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "/".to_owned());

        let (_, cookies) = self.hosts.iter().find(|(existing, _)| *existing == host)?;
        let mut matching: Vec<&Cookie> = cookies
            .iter()
            .filter(|cookie| path_matches(&request_path, &cookie.path))
            .collect();

        if matching.is_empty() {
            return None;
        }

        matching.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));

        Some(
            matching
                .iter()
                .map(|cookie| format!("{}={}", cookie.name, cookie.value))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    /// Exports the jar as `{host: {name: {value, path}}}`, the shape stored in the session cache.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let hosts: Map<String, Value> = self
            .hosts
            .iter()
            .map(|(host, cookies)| {
                let cookies: Map<String, Value> = cookies
                    .iter()
                    .map(|cookie| {
                        (
                            cookie.name.clone(),
                            json!({"value": cookie.value, "path": cookie.path}),
                        )
                    })
                    .collect();

                (host.clone(), Value::Object(cookies))
            })
            .collect();

        Value::Object(hosts)
    }

    /// Replaces the jar with an export made by [`CookieStore::to_value`]. Returns `false` and
    /// leaves the jar untouched when the shape is not valid.
    pub fn replace_with(&mut self, value: &Value) -> bool {
        let Some(parsed) = parse_export(value) else {
            return false;
        };

        self.hosts = parsed;

        true
    }

    /// Removes every cookie.
    pub fn clear(&mut self) {
        self.hosts.clear();
    }

    /// True when the jar holds no host at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }
}

struct ParsedCookie<'a> {
    name: &'a str,
    value: &'a str,
    path: String,
    remove: bool,
}

impl<'a> ParsedCookie<'a> {
    fn parse(header: &'a str, now: f64) -> Option<Self> {
        let mut parts = header.split(';').map(str::trim);
        let (name, value) = parts
            .next()
            .and_then(|pair| pair.split_once('='))
            .map(|(name, value)| (name.trim(), value.trim()))?;

        if name.is_empty() {
            return None;
        }

        let mut parsed = Self {
            name,
            value,
            path: "/".to_owned(),
            remove: value.is_empty(),
        };

        for attribute in parts {
            parsed.apply_attribute(attribute, now);
        }

        Some(parsed)
    }

    fn apply_attribute(&mut self, attribute: &str, now: f64) {
        let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
        let value = value.trim();

        match name.trim().to_ascii_lowercase().as_str() {
            "path" if value.starts_with('/') => value.clone_into(&mut self.path),
            "max-age" if value.parse::<i64>().is_ok_and(|age| age <= 0) => self.remove = true,
            "expires" if expires_before(value, now) => self.remove = true,
            _ => {}
        }
    }
}

fn expires_before(value: &str, now: f64) -> bool {
    parse_http_date(value).is_some_and(|at| int_to_float(at) < now)
}

fn parse_export(value: &Value) -> Option<Vec<HostCookies>> {
    value
        .as_object()?
        .iter()
        .map(|(host, cookies)| {
            let cookies = cookies
                .as_object()?
                .iter()
                .map(|(name, cookie)| {
                    Some(Cookie {
                        name: name.clone(),
                        value: cookie.get("value")?.as_str()?.to_owned(),
                        path: cookie.get("path")?.as_str()?.to_owned(),
                    })
                })
                .collect::<Option<Vec<_>>>()?;

            Some((host.clone(), cookies))
        })
        .collect()
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    request_path == cookie_path
        || request_path.starts_with(&format!("{}/", cookie_path.trim_end_matches('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_cookies_per_host_and_path() {
        let mut jar = CookieStore::new();
        jar.capture(
            "https://a.example/x",
            &["one=1; Path=/", "two=2; Path=/deep/"],
            0.0,
        );
        jar.capture("https://b.example/x", &["other=3"], 0.0);

        assert_eq!(
            jar.header_for("https://a.example/deep/page").as_deref(),
            Some("two=2; one=1")
        );
        assert_eq!(
            jar.header_for("https://a.example/").as_deref(),
            Some("one=1")
        );
        assert_eq!(
            jar.header_for("https://b.example/").as_deref(),
            Some("other=3")
        );
        assert_eq!(jar.header_for("https://c.example/"), None);
    }

    #[test]
    fn removes_expired_and_emptied_cookies() {
        let mut jar = CookieStore::new();
        jar.capture("https://a.example/", &["a=1", "b=2", "c=3", "d=4"], 100.0);
        jar.capture(
            "https://a.example/",
            &[
                "a=",
                "b=2; Max-Age=0",
                "c=3; Expires=Thu, 01 Jan 1970 00:00:01 GMT",
                "d=5; Expires=Fri, 01 Jan 2100 00:00:00 GMT",
                "=ignored",
            ],
            100.0,
        );

        assert_eq!(jar.header_for("https://a.example/").as_deref(), Some("d=5"));
    }

    #[test]
    fn round_trips_through_the_cache_shape() {
        let mut jar = CookieStore::new();
        jar.capture("https://a.example/", &["a=1; Path=/p"], 0.0);
        let mut copy = CookieStore::new();

        assert!(copy.replace_with(&jar.to_value()));
        assert_eq!(copy, jar);
        assert!(!copy.replace_with(&json!({"a.example": {"x": "nope"}})));
        assert!(!copy.is_empty());
        copy.clear();
        assert!(copy.is_empty());
    }
}
