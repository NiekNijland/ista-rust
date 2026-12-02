# Contributing

Contributions are welcome. Before opening a pull request run `scripts/check.sh` (set `FULL=1` for the coverage gate); see [docs/testing.md](docs/testing.md).

- Include a regression test for every bug fix and update the Markdown examples when the public API changes.
- Follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). Public types implement `Debug`, every public item has a doc comment and fallible operations return `ista::Error` instead of panicking.
- No `unwrap`, `expect`, `panic!` or `#[allow]` in library code. Where a lint is wrong for one spot use `#[expect(lint, reason = "...")]`.
- Keep `Cargo.lock` committed so CI is reproducible.
- Never commit real names, addresses, customer ids, user keys, cookies, CSRF tokens or credentials. Fixtures hold obvious placeholders; replace every session value of a captured page before adding it.
- Error messages must never contain credentials, cookies, tokens, response bodies or URL query strings.
- Do not add comments beyond doc comments, and no em-dashes in text.
