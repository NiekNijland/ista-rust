use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::BoxFuture;

/// Source of sleeping, injectable so tests do not have to wait.
pub trait Clock: Send + Sync {
    /// Sleeps for the given number of milliseconds.
    fn sleep_milliseconds(&self, milliseconds: u64) -> BoxFuture<'_, ()>;

    /// Current time as unix seconds, used to resolve `Retry-After` dates and `last_request_at`.
    fn now(&self) -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64())
    }
}

/// Clock backed by `tokio::time::sleep`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioClock;

impl Clock for TokioClock {
    fn sleep_milliseconds(&self, milliseconds: u64) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if milliseconds > 0 {
                tokio::time::sleep(Duration::from_millis(milliseconds)).await;
            }
        })
    }
}
