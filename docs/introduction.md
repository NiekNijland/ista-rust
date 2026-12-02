---
title: Introduction
weight: 1
---

Async Rust client for the Ista energy consumption portal at `mijn.ista.nl`.

- Reads the customers (dwellings), billing services and periods, meters, temperatures, the month-by-month history and the building averages.
- Follows the current login chain: browser navigation headers, the Keycloak OpenID Connect login, a cookie session plus the CSRF token.
- Reads the account profile and the display language settings (read-only).
- Retries with jittered backoff, request delays, request windows, session cookies per host, proxies and polling of `MonthValues` while the server answers HTTP 425.
- Pluggable HTTP transport, clock and cache so tests never need the network.

```rust
use ista::{Ista, IstaClient};

# async fn run() -> Result<(), ista::Error> {
let ista = Ista::new("your@email.com", "your-password")?;
let user_values = ista.get_user_values().await?;

println!("{} dwelling(s)", user_values.customers.len());
# Ok(())
# }
```

This is the Rust port of [ista-php](https://github.com/nieknijland/ista-php). Behaviour follows the PHP package, with Rust idioms: `Result` instead of exceptions, an `Error` enum instead of an exception hierarchy, async functions instead of blocking calls, `time::Date` instead of `DateTimeImmutable`.

The login chain is unverified against the live site, see [Login flow](login-flow.md).
