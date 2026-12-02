---
title: Installation and setup
weight: 2
---

Add the crate as a git dependency:

```toml
[dependencies]
ista = { git = "https://github.com/NiekNijland/ista-rust" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

The crate needs a Tokio runtime. HTTP is done with `reqwest` using rustls, so no system OpenSSL is required. HTML is read with `scraper`, dates are `time::Date`. The minimum supported Rust version is 1.89.

## Features

| Feature | Description |
|---|---|
| `testing` | Enables `ista::testing` with `FakeIsta`, `FakeTransport`, `FakeClock` and factories. |

## Building a client

```rust
use ista::{Config, Ista};

# fn run() -> Result<(), ista::Error> {
let ista = Ista::builder("your@email.com", "your-password")
    .config(Config::new().with_max_retries(2).with_request_delay_milliseconds(250))
    .build()?;
# Ok(())
# }
```

`IstaBuilder` also accepts a cache (`.cache(Arc<dyn Cache>)`), a clock (`.clock(...)`) and a transport (`.transport(...)`). `Ista::new(username, password)` uses the defaults.

## Release status

The crate is not published to crates.io (`publish = false`). Depend on it through git and pin a revision or tag for reproducible builds.
