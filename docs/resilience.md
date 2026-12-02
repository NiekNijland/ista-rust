---
title: Resilience
weight: 5
---

Every request goes through one engine (`HttpEngine`) that applies the same resilience options as the other MotorMonitor client packages. Set them on `Config` (the PHP package uses camelCase names for the same options).

```rust
use ista::{Config, Ista};

# fn run() -> Result<(), ista::Error> {
let ista = Ista::builder("your@email.com", "your-password")
    .config(
        Config::new()
            .with_request_timeout_seconds(10.0)
            .with_max_retries(2)
            .with_retry_delay_milliseconds(200)
            .with_request_delay_milliseconds(500)
            .with_request_delay_jitter_milliseconds(250)
            .with_max_requests_per_window(100)
            .with_monthly_max_attempts(20)
            .with_proxy_url("socks5://127.0.0.1:9050"),
    )
    .build()?;
# Ok(())
# }
```

| Option | Default | Meaning |
|---|---|---|
| `request_timeout_seconds` | `10.0` | Request timeout, must be greater than 0 |
| `max_retries` | `0` | Extra attempts after a transport error, 403, 429 or 5xx (`0` means one attempt) |
| `retry_delay_milliseconds` | `200` | Base for exponential backoff (`base * 2^(attempt-1)`, +-25% jitter); `0` disables it (a `Retry-After` header is still honoured) |
| `default_headers` | empty | Headers merged over the browser headers (names compared case insensitively) |
| `request_delay_milliseconds` | `0` | Delay between operations (skipped before the first) |
| `request_delay_jitter_milliseconds` | `0` | Random `0..jitter` added to that delay |
| `max_requests_per_window` | `0` | Max HTTP attempts until `reset_stats()`; `0` is unlimited. Exceeding it returns `Error::RequestLimit` |
| `proxy_url` | none | Proxy URL with scheme and host |
| `monthly_max_attempts` | `10` | Polls of `get_monthly_consumption()` while the server answers 425 |
| `cache_ttl` | `3600` | Time to live of cached entries and of the cached session |

The clock (`Clock` trait, `TokioClock` by default) and the transport (`HttpTransport` trait, `ReqwestTransport` by default) are injectable through the builder. Invalid values return `Error::Configuration` from `build()`.

- 429 and 5xx are retried, 403 is retried after clearing the session cookies, transport errors are retried.
- On 429 and 503 a `Retry-After` header (seconds or HTTP date) is honoured when it is larger than the backoff, capped at 60 seconds.
- Redirects (301, 302, 303, 307, 308) are followed up to 5 times by the engine itself; 301/302/303 turn a POST into a body-less GET, 307/308 replay the request.
- Cookies are kept per host (`mijn.ista.nl` and `login.ista.com` never see each other's) and honour `Path`, `Max-Age` and `Expires`.
- The credential POST is never retried.

## Stats

```rust
use ista::IstaClient;

# fn run(ista: &ista::Ista) {
let stats = ista.stats();
// requests, successes, failures (transport errors and 5xx), content_failures (other non-success),
// retries, session_resets, last_request_at (unix seconds or None), total_sleep_ms
ista.reset_stats();    // zeroes the stats and reopens the request window
ista.reset_session();  // clears cookies and the cached session
# }
```
