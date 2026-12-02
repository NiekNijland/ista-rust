use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

type Entries = BTreeMap<String, (Value, Instant)>;

/// Minimal cache for parsed results and the session, keyed by string and storing JSON.
///
/// Implement it on top of Redis, a file store or anything else. Failures should be swallowed:
/// a broken cache must never break a request. The session (cookies and CSRF token) is stored
/// here too, so treat the cache like a credential store.
pub trait Cache: Send + Sync {
    /// Returns the cached value, if present and not expired.
    fn get(&self, key: &str) -> Option<Value>;

    /// Stores a value for `ttl_seconds`.
    fn set(&self, key: &str, value: Value, ttl_seconds: u64);

    /// Removes a value.
    fn delete(&self, key: &str);
}

/// Simple in-memory [`Cache`] that honours the time to live. Its `Debug` output hides the
/// entries, which can hold the session.
#[derive(Default)]
pub struct MemoryCache {
    entries: Mutex<Entries>,
}

impl std::fmt::Debug for MemoryCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryCache")
            .field("entries", &self.len())
            .finish()
    }
}

impl MemoryCache {
    /// Creates an empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true when a non-expired entry exists for the key.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Number of stored entries, including expired ones that were not read yet.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// True when nothing is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Cache for MemoryCache {
    fn get(&self, key: &str) -> Option<Value> {
        let mut entries = self.lock();
        match entries.get(key) {
            Some((value, expires_at)) if *expires_at > Instant::now() => Some(value.clone()),
            Some(_) => {
                entries.remove(key);
                None
            }
            None => None,
        }
    }

    fn set(&self, key: &str, value: Value, ttl_seconds: u64) {
        let expires_at = Instant::now() + Duration::from_secs(ttl_seconds);
        self.lock().insert(key.to_owned(), (value, expires_at));
    }

    fn delete(&self, key: &str) {
        self.lock().remove(key);
    }
}

/// Optional cache with a fixed time to live, used by the client and the authenticator.
#[derive(Clone)]
pub struct CacheStore {
    cache: Option<Arc<dyn Cache>>,
    ttl_seconds: u64,
}

impl std::fmt::Debug for CacheStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheStore")
            .field("enabled", &self.cache.is_some())
            .field("ttl_seconds", &self.ttl_seconds)
            .finish()
    }
}

impl CacheStore {
    /// Creates a store; without a cache every operation is a no-op.
    #[must_use]
    pub fn new(cache: Option<Arc<dyn Cache>>, ttl_seconds: u64) -> Self {
        Self { cache, ttl_seconds }
    }

    /// Returns the cached JSON object hydrated by `hydrate`, or `None` when nothing usable is
    /// cached or the hydrator rejects it.
    pub fn fetch<T, F>(&self, key: &str, hydrate: F) -> Option<T>
    where
        F: FnOnce(&Value) -> Option<T>,
    {
        let cached = self.cache.as_ref()?.get(key)?;

        if !cached.is_object() {
            return None;
        }

        hydrate(&cached)
    }

    /// Stores a value for the configured time to live.
    pub fn store(&self, key: &str, value: Value) {
        if let Some(cache) = &self.cache {
            cache.set(key, value, self.ttl_seconds);
        }
    }

    /// Removes a value.
    pub fn forget(&self, key: &str) {
        if let Some(cache) = &self.cache {
            cache.delete(key);
        }
    }
}
