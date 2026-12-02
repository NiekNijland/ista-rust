use std::collections::BTreeMap;
use std::fmt;

use crate::error::{Error, Result};

/// Options of an [`Ista`](crate::Ista) client.
///
/// Every option has the same default as the PHP package. Use the `with_*` methods to override.
/// The `Debug` output hides header values and the proxy URL, which can hold credentials.
/// Options that cannot be negative in PHP (retries, delays, window size) are unsigned here, so
/// only the timeout, the polling attempts and the proxy URL need validating.
///
/// ```
/// use ista::Config;
///
/// let config = Config::new()
///     .with_max_retries(2)
///     .with_retry_delay_milliseconds(500)
///     .with_request_timeout_seconds(10.0);
///
/// assert!(config.validate().is_ok());
/// ```
#[derive(Clone, PartialEq)]
pub struct Config {
    /// Time to live of cached entries and of the cached session in seconds.
    pub cache_ttl: u64,
    /// Request timeout in seconds, must be greater than zero.
    pub request_timeout_seconds: f64,
    /// Number of retries on transport failures and HTTP 403, 429 and 5xx responses.
    pub max_retries: u32,
    /// Base delay between retries in milliseconds, doubled per attempt with 25% jitter.
    pub retry_delay_milliseconds: u64,
    /// Headers merged over the browser headers, names compared case insensitively.
    pub default_headers: BTreeMap<String, String>,
    /// Fixed delay between operations in milliseconds, none before the first operation.
    pub request_delay_milliseconds: u64,
    /// Random extra delay (0 to this value) added to the request delay, in milliseconds.
    pub request_delay_jitter_milliseconds: u64,
    /// Maximum number of HTTP attempts until `reset_stats()` is called, `0` for unlimited.
    pub max_requests_per_window: u64,
    /// Optional proxy URL with a scheme and a host.
    pub proxy_url: Option<String>,
    /// How often `get_monthly_consumption()` polls while the server is still preparing the data.
    pub monthly_max_attempts: u32,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("cache_ttl", &self.cache_ttl)
            .field("request_timeout_seconds", &self.request_timeout_seconds)
            .field("max_retries", &self.max_retries)
            .field("retry_delay_milliseconds", &self.retry_delay_milliseconds)
            .field(
                "default_headers",
                &self.default_headers.keys().collect::<Vec<_>>(),
            )
            .field(
                "request_delay_milliseconds",
                &self.request_delay_milliseconds,
            )
            .field(
                "request_delay_jitter_milliseconds",
                &self.request_delay_jitter_milliseconds,
            )
            .field("max_requests_per_window", &self.max_requests_per_window)
            .field("proxy_url", &self.proxy_url.as_ref().map(|_| "[set]"))
            .field("monthly_max_attempts", &self.monthly_max_attempts)
            .finish()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cache_ttl: 3600,
            request_timeout_seconds: 10.0,
            max_retries: 0,
            retry_delay_milliseconds: 200,
            default_headers: BTreeMap::new(),
            request_delay_milliseconds: 0,
            request_delay_jitter_milliseconds: 0,
            max_requests_per_window: 0,
            proxy_url: None,
            monthly_max_attempts: 10,
        }
    }
}

impl Config {
    /// Creates a config with the default options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the cache time to live in seconds.
    #[must_use]
    pub fn with_cache_ttl(mut self, seconds: u64) -> Self {
        self.cache_ttl = seconds;
        self
    }

    /// Sets the request timeout in seconds.
    #[must_use]
    pub fn with_request_timeout_seconds(mut self, seconds: f64) -> Self {
        self.request_timeout_seconds = seconds;
        self
    }

    /// Sets the maximum number of retries.
    #[must_use]
    pub fn with_max_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    /// Sets the base retry delay in milliseconds.
    #[must_use]
    pub fn with_retry_delay_milliseconds(mut self, milliseconds: u64) -> Self {
        self.retry_delay_milliseconds = milliseconds;
        self
    }

    /// Sets headers merged over the browser headers.
    #[must_use]
    pub fn with_default_headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.default_headers = headers
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self
    }

    /// Sets the delay between operations in milliseconds.
    #[must_use]
    pub fn with_request_delay_milliseconds(mut self, milliseconds: u64) -> Self {
        self.request_delay_milliseconds = milliseconds;
        self
    }

    /// Sets the random jitter added to the request delay in milliseconds.
    #[must_use]
    pub fn with_request_delay_jitter_milliseconds(mut self, milliseconds: u64) -> Self {
        self.request_delay_jitter_milliseconds = milliseconds;
        self
    }

    /// Sets the maximum number of HTTP attempts per window, `0` for unlimited.
    #[must_use]
    pub fn with_max_requests_per_window(mut self, requests: u64) -> Self {
        self.max_requests_per_window = requests;
        self
    }

    /// Sets the proxy URL.
    #[must_use]
    pub fn with_proxy_url<S: Into<String>>(mut self, proxy_url: S) -> Self {
        self.proxy_url = Some(proxy_url.into());
        self
    }

    /// Sets the number of `MonthValues` polls.
    #[must_use]
    pub fn with_monthly_max_attempts(mut self, attempts: u32) -> Self {
        self.monthly_max_attempts = attempts;
        self
    }

    /// Checks the options.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`] when the timeout is not greater than zero, the polling
    /// attempts are zero or the proxy URL has no scheme and host.
    pub fn validate(&self) -> Result<()> {
        if !self.request_timeout_seconds.is_finite() || self.request_timeout_seconds <= 0.0 {
            return Err(Error::configuration(
                "requestTimeoutSeconds must be greater than 0",
            ));
        }

        if self.monthly_max_attempts < 1 {
            return Err(Error::configuration(
                "monthlyMaxAttempts must be 1 or greater",
            ));
        }

        if let Some(proxy_url) = &self.proxy_url {
            let valid = reqwest::Url::parse(proxy_url)
                .is_ok_and(|url| url.host_str().is_some_and(|host| !host.is_empty()));

            if !valid {
                return Err(Error::configuration(
                    "proxyUrl must be a valid URL with a scheme and host",
                ));
            }
        }

        Ok(())
    }
}
