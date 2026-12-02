# Ista Rust

[![CI](https://github.com/NiekNijland/ista-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/NiekNijland/ista-rust/actions/workflows/ci.yml)

Async Rust client for the Ista energy consumption portal at `mijn.ista.nl`. This is the Rust port of [ista-php](https://github.com/nieknijland/ista-php).

> **Status: the login chain is unverified against the live site.** The portal changed its login in late 2026 (browser navigation headers, a Keycloak OpenID Connect flow, a cookie session plus CSRF token). This crate follows that flow, but the credential POST and the `/signin-oidc` callback could not be tested against the real site: they are covered by offline tests whose fixtures are shaped like the live pages (the Keycloak page is an anonymised copy). The API calls after the login follow what was observed on a signed-in session. Expect to adjust the login step if the live flow differs, and please report what you see.
>
> To check it yourself with your own account, run the `#[ignore]`d live tests. The credentials are read from your environment only and are never stored or logged:
>
> ```bash
> ISTA_USERNAME='you@example.com' ISTA_PASSWORD='your-password' \
>   cargo test --all-features --test live -- --ignored --test-threads=1
> ```

## Installation

Add the crate as a git dependency in your `Cargo.toml`:

```toml
[dependencies]
ista = { git = "https://github.com/NiekNijland/ista-rust" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

To use the fakes and factories in your own tests, enable the `testing` feature in your dev dependencies:

```toml
[dev-dependencies]
ista = { git = "https://github.com/NiekNijland/ista-rust", features = ["testing"] }
```

The minimum supported Rust version is 1.89.

## Quick start

```rust
use ista::{Ista, IstaClient};

#[tokio::main]
async fn main() -> Result<(), ista::Error> {
    let ista = Ista::new("your@email.com", "your-password")?;

    let user_values = ista.get_user_values().await?;

    if let Some(customer) = user_values.customers.first() {
        for service in &customer.consumption.services {
            println!("Current usage: {}", service.total_now);
            println!("Previous year: {}", service.total_previous);

            for meter in &service.current_meters {
                println!("  {}: {}", meter.position, meter.value);
            }
        }
    }

    Ok(())
}
```

Import the `IstaClient` trait to call the methods. It is implemented by `Ista` and by the `FakeIsta` of the `testing` feature.

## Documentation

- **[Introduction](docs/introduction.md)**: What the crate does and how it maps to the PHP package
- **[Installation and setup](docs/installation-and-setup.md)**: Dependencies, features, runtime
- **[Usage](docs/usage.md)**: Methods, monthly data and HTTP 425, caching, data types, errors
- **[Login flow](docs/login-flow.md)**: The login chain, session handling and what is unverified
- **[Resilience](docs/resilience.md)**: Options, retries, `Retry-After`, redirects, cookies, stats
- **[Testing](docs/testing.md)**: `FakeIsta`, `FakeTransport`, `FakeClock`, factories, live tests
- **[Changelog](docs/changelog.md)**

## Development

```bash
scripts/check.sh           # fmt, clippy, tests, doctests, docs, deny, machete, typos
FULL=1 scripts/check.sh    # plus the coverage gate (85% lines)
```

See [CONTRIBUTING](CONTRIBUTING.md) and [SECURITY](SECURITY.md).

## License

The MIT License (MIT). Please see [License File](LICENSE.md) for more information.
