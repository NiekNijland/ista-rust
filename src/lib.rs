//! Async client for the Ista energy consumption portal at [mijn.ista.nl](https://mijn.ista.nl).
//!
//! This is the Rust port of the `ista-php` package. It follows the current login flow of the
//! portal (browser navigation headers, a Keycloak OpenID Connect login, a cookie session plus
//! CSRF token), returns strongly typed values and handles retries, backoff, request windows,
//! session caching and the polling of `MonthValues`.
//!
//! The login chain is unverified against the live site: the credential POST and the
//! `/signin-oidc` callback could only be covered by offline tests.
//!
//! ```no_run
//! use ista::{Ista, IstaClient};
//!
//! # async fn run() -> Result<(), ista::Error> {
//! let ista = Ista::new("your@email.com", "your-password")?;
//!
//! let user_values = ista.get_user_values().await?;
//!
//! if let Some(customer) = user_values.customers.first() {
//!     for service in &customer.consumption.services {
//!         println!("{} (previous year {})", service.total_now, service.total_previous);
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Enable the `testing` feature for `testing::FakeIsta`, factories and fakes.

#[macro_use]
mod macros;

mod client;
mod config;
pub mod data;
mod error;
pub mod support;
#[cfg(feature = "testing")]
pub mod testing;

pub use client::{Ista, IstaBuilder, IstaClient};
pub use config::Config;
pub use error::{Error, Result};
pub use support::{AuthenticationStep, Stats};
