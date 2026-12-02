---
title: Login flow
weight: 4
---

> The login chain is unverified against the live site: the credential POST and the `/signin-oidc` callback could not be tested. The offline tests use fixtures shaped like the live pages.

The portal changed in late 2026; this crate follows the observed flow:

1. `GET https://mijn.ista.nl/home/login` redirects to the Keycloak login page on `login.ista.com`. The old entry point `/home/index` no longer starts the login. **Requests without browser navigation headers (`Sec-Fetch-*`, `Accept: text/html`, ...) get an empty HTTP 401**, so every request carries a browser header set from one place (`BrowserHeaders`). Extend or override it with `Config::with_default_headers`.
2. The credentials are posted to the form action of that page (the form id is `kc-form-login`; hidden fields are forwarded; the action is entity decoded by the HTML parser and may only point to `login.ista.com` or `mijn.ista.nl` over https). The credential POST is never retried.
3. Keycloak answers with a `form_post` page whose hidden fields are posted to `/signin-oidc`, which sets the session cookies and redirects to `/Home`. If the answer to the credentials already is an authenticated page, this step is skipped.
4. There is no JWT any more. The session is the cookie jar plus the CSRF token from `<meta name="csrf-token">` on `/Home`. API calls are `POST` with `Content-Type: application/json`, the portal's static `Authorization: Bearer ...` constant (public, taken from its own JavaScript), the `X-CSRF-TOKEN-ista-NL_TP` header and the cookies. `GET /api/Authorization/RefreshToken` extends the session; the client calls it when the session is older than ten minutes.

The session (cookies and CSRF token) is stored in the cache under `ista:session` when you configure a cache, so a new process reuses it. When a call is answered with HTTP 401 (or a page lands on the login host, or a cached session yields no customers) the client logs in again **once** and repeats the call; that re-login counts as a retry in the stats. A second 401 becomes `Error::Authentication`, there is no loop.

Failures state the step and HTTP status without leaking secrets, for example `Ista authentication failed at step "login page" (HTTP 401).`. The steps are `login page`, `credential submission`, `OIDC callback` and `session establishment`.

## Running the live tests

```bash
ISTA_USERNAME='you@example.com' ISTA_PASSWORD='your-password' \
  cargo test --all-features --test live -- --ignored --test-threads=1
```

The tests read only these two environment variables. Without them the tests print a hint and return.
