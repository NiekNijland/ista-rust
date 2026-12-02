---
title: Changelog
weight: 99
---

# Changelog

All notable changes to `ista` will be documented in this file.

## Unreleased

### Added

- Rust port of `ista-php` at the state of its `fix/login-flow-and-resilience` branch: login chain (`/home/login`, Keycloak form, `/signin-oidc`), `get_user_values`, `get_consumption_values`, `get_monthly_consumption` with polling on HTTP 425, `get_consumption_averages`, `get_profile`, `get_settings`, `refresh_session`, `stats`, `reset_stats` and `reset_session`.
- Resilience engine: retries with jittered backoff, `Retry-After`, redirects, per-host cookies, request delay, request window and proxy, with injectable `HttpTransport`, `Clock` and `Cache`.
- Session caching under `ista:session` and exactly one re-login on an expired session.
- `testing` feature: `FakeIsta`, `FakeTransport`, `FakeClock` and factories.
- Live tests (`#[ignore]`d) that read `ISTA_USERNAME` and `ISTA_PASSWORD` from the environment.

### Known limitations

- The login chain is unverified against the live site (credential POST and `/signin-oidc` callback).
