# Publishing

Everything is prepared; publishing needs your accounts. Release binaries are built by
`.github/workflows/release.yml` when a `v*` tag is pushed (Linux, macOS, Windows, WebAssembly,
SHA-256 checksums).

## One-time setup (about 10 minutes)
Add three repository secrets (GitHub, Settings, Secrets and variables, Actions):

| Secret | Where to get it |
|---|---|
| `CARGO_REGISTRY_TOKEN` | crates.io, Account Settings, API Tokens (scope: publish-new, publish-update) |
| `NPM_TOKEN` | npmjs.com, Access Tokens, Automation token |
| `PYPI_API_TOKEN` | pypi.org, Account settings, API tokens |

Then run the **publish** workflow (Actions tab, Run workflow). Each job skips itself when its secret is
missing, so you can do one registry at a time (`what` = `crates`, `npm`, `pypi` or `all`).

## Names
- crates.io: `rexact-cli` (installs the `rexact` program: `cargo install rexact-cli`) plus the library
  crates `rexact-unicode`, `rexact-syntax`, `rexact-core`, `rexact-check`, `rexact-engines`,
  `rexact-extract`, `rexact-analysis`, `rexact-api`. They are published in that dependency order.
- npm: **`rexact-regex`**. The name `rexact` on npm belongs to an unrelated project.
- PyPI: `rexact` (pure-Python bindings; needs the `rexact` binary on `PATH`).

## Manual commands (instead of the workflow)
```
cargo login
for c in rexact-unicode rexact-syntax rexact-core rexact-check rexact-engines rexact-extract rexact-analysis rexact-api rexact-cli; do cargo publish -p $c; sleep 20; done
scripts/build-web.ps1 && cd npm/rexact && npm login && npm publish --access public
cd python && python -m build && twine upload dist/*
```

## Notes
- A `cargo install`ed binary has no helper programs for the Go, Rust-regex, PCRE2 and Java reference
  engines (they live in `oracle/`); `--cross-check` lists them as unavailable. Node and Python are used
  when installed. Set `REXACT_HELPER_DIR` to a checkout containing built helpers to enable the rest.
- Leaf crates were checked with `cargo publish --dry-run`; crates that depend on others can only be
  dry-run after their dependencies exist on crates.io.
