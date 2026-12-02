use serde::{Deserialize, Serialize};

/// Request statistics of a client, mirroring `getStats()` of the PHP package.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Stats {
    /// Total HTTP requests attempted, including retries and redirects.
    pub requests: u64,
    /// Operations that ended in a successful response.
    pub successes: u64,
    /// Transport style failures (network errors, HTTP 5xx, window limit).
    pub failures: u64,
    /// Content failures: HTTP 4xx (and other non-success, non-5xx) answers.
    pub content_failures: u64,
    /// Number of retried attempts, including the single re-login after an expired session.
    pub retries: u64,
    /// Number of session cookie resets.
    pub session_resets: u64,
    /// Unix timestamp (seconds) of the last request attempt.
    pub last_request_at: Option<f64>,
    /// Total time slept for delays, retries and polling, in milliseconds.
    pub total_sleep_ms: f64,
}
