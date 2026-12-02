# AGENTS.md

Rust client for the Ista energy consumption portal (`mijn.ista.nl`), ported from `ista-php`.

- Run `scripts/check.sh` (`FULL=1` adds the coverage floor of 85% lines). It must exit 0 with zero findings.
- Lints are strict (see `Cargo.toml`, `clippy.toml`). No `#[allow]`; use `#[expect(lint, reason = "...")]` sparingly.
- Every request goes through `support::HttpEngine`, which owns the browser headers (`BrowserHeaders`, the single place for headers), redirects, per-host cookies, retries, `Retry-After`, the request window and the stats. Never bypass it.
- mijn.ista.nl answers an empty 401 to requests without browser navigation headers (`Sec-Fetch-*`).
- A 401 on an API call triggers exactly one re-login; a second 401 is `Error::Authentication`. Never turn this into a loop. The credential POST is never retried.
- Offline tests only: no test may call the live site. The live tests in `tests/live.rs` are `#[ignore]`d and read `ISTA_USERNAME` and `ISTA_PASSWORD` from the environment. Never request or store real credentials.
- Fixtures are anonymised; never commit real names, addresses, customer ids, user keys, cookies or tokens.
- No comments beyond doc comments, no em-dashes.
