---
title: Testing
weight: 6
---

The crate ships test doubles and factories behind the `testing` cargo feature, for downstream consumers and for this crate's own tests.

## FakeIsta

`FakeIsta` implements `IstaClient` and lets you seed results, force errors and assert method calls. Write your application code against a generic `C: IstaClient` to swap it in:

```rust
use ista::IstaClient;
use ista::testing::{FakeIsta, UserValuesResultFactory};

# async fn run() {
let fake = FakeIsta::new();
fake.seed_user_values_result(UserValuesResultFactory::make());

let result = fake.get_user_values().await.unwrap();

fake.assert_called("get_user_values");
fake.assert_called_times("get_user_values", 1);
# }
```

Seeded results are consumed in FIFO order; an exhausted queue returns an `Error::Client` ("No ... seeded in FakeIsta"). `should_throw(error)` makes every call fail, `seed_stats(stats)` sets what `stats()` returns, and `recorded_calls()` returns every call with its arguments. `reset_session()` increments `session_resets`.

## FakeTransport and FakeClock

`FakeTransport` replays queued `HttpResponse`s (or transport errors, or a function that builds the reply from the request) and records every `HttpRequest`, so you can test the real `Ista` client without the network:

```rust
use std::sync::Arc;

use ista::support::HttpResponse;
use ista::testing::{FakeClock, FakeTransport};
use ista::Ista;

# fn run() -> Result<(), ista::Error> {
let transport = Arc::new(FakeTransport::new().with_response(HttpResponse::new(200, "{}")));
let ista = Ista::builder("user", "password")
    .transport(transport.clone())
    .clock(Arc::new(FakeClock::new()))
    .build()?;
# Ok(())
# }
```

`FakeClock` records the requested sleeps (`sleep_calls()`) instead of sleeping and advances its time, so retry and polling tests never wait.

## Factories

Every DTO has a factory with a `make()` that returns sensible fictional defaults; adjust fields with struct update syntax:

```rust
use ista::data::Meter;
use ista::testing::MeterFactory;

let meter = Meter { value: 200, ..MeterFactory::make() };
```

| Factory | Creates |
|---|---|
| `UserValuesResultFactory`, `CustomerFactory`, `ConsumptionPeriodFactory` | `UserValuesResult`, `Customer`, `ConsumptionPeriod` |
| `ServiceComparisonFactory`, `MeterFactory` | `ServiceComparison`, `Meter` |
| `BillingServiceFactory`, `BillingPeriodFactory` | `BillingService`, `BillingPeriod` |
| `ConsumptionAverageResultFactory`, `ConsumptionValuesResultFactory` | The averages and values results |
| `MonthlyConsumptionResultFactory`, `MonthlyConsumptionFactory`, `MonthlyServiceConsumptionFactory`, `MonthlyDeviceConsumptionFactory` | The monthly types |
| `ProfileFactory`, `SettingsFactory` | `Profile`, `Settings` |

## This crate's own tests

```bash
scripts/check.sh           # everything below
cargo nextest run --all-features
cargo test --all-features --doc
```

The default test run is fully offline. The live tests in `tests/live.rs` are `#[ignore]`d, see [Login flow](login-flow.md).
