//! Offline test suite: every module drives the crate through the fake transport and clock.
#![cfg(test)]
#![cfg(feature = "testing")]

#[path = "suite/authenticator.rs"]
mod authenticator;
#[path = "suite/client.rs"]
mod client;
#[path = "suite/common.rs"]
mod common;
#[path = "suite/config.rs"]
mod config;
#[path = "suite/data.rs"]
mod data;
#[path = "suite/engine.rs"]
mod engine;
#[path = "suite/fakes.rs"]
mod fakes;
#[path = "suite/session.rs"]
mod session;
