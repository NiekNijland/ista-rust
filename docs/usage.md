---
title: Usage
weight: 3
---

All methods are on the `IstaClient` trait; import it to call them. Every method returns `ista::Result<T>`.

| Method | Description |
|--------|-------------|
| `get_user_values()` | Customers (dwellings), billing services, billing periods, current and comparison period with all meters, temperatures, `user_key` |
| `get_consumption_values(cuid, year, start, end)` | Consumption for one billing period (use the values of `Customer::consumption.billing_periods`) |
| `get_monthly_consumption(cuid)` | Month-by-month history with per-room device readings and the building average. Polls while the server answers HTTP 425 |
| `get_consumption_averages(cuid, start, end, language)` | Normalised building average ("gebouw gemiddelde") per billing service |
| `get_profile()` | Read-only account profile (name, username, e-mail, phone, MFA flag). The password is never returned |
| `get_settings()` | Read-only server-side settings: current culture and the available cultures |
| `refresh_session()` | Extends the session like the portal does every ten minutes; the client also does it on its own |
| `stats()`, `reset_stats()`, `reset_session()` | Request statistics, reopening the request window, clearing cookies and the cached session |

Not exposed on purpose: everything that writes (`/api/profile/set`, `/Settings/SetCulture`, account deletion). The pages `/Home`, `/Home/Graph`, `/Home/Monthly` and `/Home/Data` are static shells that render the data of the endpoints above in the browser.

```rust
use ista::{Ista, IstaClient};

# async fn run() -> Result<(), ista::Error> {
let ista = Ista::new("your@email.com", "your-password")?;
let user_values = ista.get_user_values().await?;
let customer = &user_values.customers[0];
let period = &customer.consumption.billing_periods[1];

let values = ista
    .get_consumption_values(&customer.cuid, period.year, &period.start, &period.end)
    .await?;
let averages = ista
    .get_consumption_averages(
        &customer.cuid,
        customer.consumption.start,
        customer.consumption.end,
        "nl",
    )
    .await?;
let months = ista.get_monthly_consumption(&customer.cuid).await?;
# Ok(())
# }
```

## Monthly data and HTTP 425

The server prepares month values on demand and answers `425 Too Early` until they are ready, which can take minutes (the portal polls for up to 30 minutes). `get_monthly_consumption()` polls like the portal does: 2 s doubling to 15 s, `Retry-After` wins, at most `monthly_max_attempts` times (default 10). A partial answer (`has_months < show_months`) is returned when the attempts run out and is not cached; if nothing arrived at all an `Error::NotReady` is returned. Raise `monthly_max_attempts` if you are willing to wait longer. `MonthlyConsumptionResult::is_complete()` tells the two apart.

## Caching

Pass any `Cache` (a minimal JSON key/value trait, `MemoryCache` is included) to cache API responses and the session:

```rust
use std::sync::Arc;

use ista::support::MemoryCache;
use ista::{Config, Ista};

# fn run() -> Result<(), ista::Error> {
let ista = Ista::builder("your@email.com", "your-password")
    .config(Config::new().with_cache_ttl(86_400))
    .cache(Arc::new(MemoryCache::new()))
    .build()?;
# Ok(())
# }
```

| Key pattern | Data |
|-------------|------|
| `ista:session` | Session cookies and CSRF token (treat the cache like a credential store) |
| `ista:user-values` | `get_user_values()` response |
| `ista:consumption-averages:{cuid}:{start}:{end}` | `get_consumption_averages()` response |
| `ista:monthly-consumption:{cuid}` | `get_monthly_consumption()` response (complete results only) |
| `ista:consumption-values:{cuid}:{year}:{start}:{end}` | `get_consumption_values()` response |

Cache failures must be swallowed by the `Cache` implementation: the client re-fetches from the API. Profile and settings are never cached.

## Data types

All responses are plain structs with public fields. Every type has `from_value(&serde_json::Value)` and `to_value()` and implements `serde::Serialize` and `serde::Deserialize` through that representation. Hydration casts like PHP does: missing or oddly typed fields become defaults. `UserValuesResult`, `Customer` and `ConsumptionPeriod` return a `Result` because the period dates (`dd-mm-yyyy`) must parse.

| Type | Description |
|-------|-------------|
| `UserValuesResult` | Top-level response with customers |
| `Customer` | A customer with address and consumption data |
| `ConsumptionPeriod` | A billing period with services, meters, and temperatures |
| `ServiceComparison` | Current vs. previous year totals for a service type |
| `Meter` | A single meter reading with all technical fields |
| `BillingService` | Service type definition (for example heating, hot water) |
| `BillingPeriod` | A billing year with start/end dates |
| `ConsumptionAverageResult` | Building average consumption |
| `ConsumptionValuesResult` | Consumption data for a specific billing period |
| `MonthlyConsumptionResult` | Monthly consumption history |
| `MonthlyConsumption`, `MonthlyServiceConsumption`, `MonthlyDeviceConsumption` | A month, its per-service totals and per-device readings |
| `Profile`, `Settings`, `Culture` | The read-only account pages |

## Errors

`ista::Error` is a `#[non_exhaustive]` enum:

| Variant | When |
|---|---|
| `Authentication` | The login flow failed; `step` (`AuthenticationStep`) and `status` say where, `source` holds the HTTP error |
| `Http` | Non-success HTTP status; `status` and `step`. Specialised: `NotFound` (404), `Gone` (410), `RateLimit` (429, `retry_after_seconds`), `NotReady` (425, `retry_after_seconds`) |
| `Transport` | No HTTP response (DNS, connect, TLS, timeout) |
| `RequestLimit` | `max_requests_per_window` exceeded |
| `Configuration` | Invalid option |
| `Client` | Anything else: undecodable response, changed HTML structure, unparsable date |

Messages state the step and the HTTP status and never contain credentials, cookies, CSRF tokens, response bodies or URL query strings. Helpers: `message()`, `status()`, `step()`, `retry_after_seconds()`, `is_http()`, `is_not_ready()`, `is_authentication()`.

```rust
use ista::{Error, IstaClient};

# async fn run(ista: ista::Ista) {
match ista.get_user_values().await {
    Ok(result) => println!("{} customers", result.customers.len()),
    Err(Error::Authentication { step, status, .. }) => eprintln!("login failed at {step} ({status:?})"),
    Err(error) => eprintln!("{error}"),
}
# }
```
