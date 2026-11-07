# Installing Rexact

| Method | Command |
|---|---|
| Cargo | `cargo install rexact-cli` |
| Prebuilt binary | download `rexact-<platform>` from the [releases page](https://github.com/aniket-3001/rexact/releases), check it against `SHA256SUMS-<platform>.txt`, put it on `PATH` as `rexact` |
| Homebrew | `brew install --formula packaging/homebrew/rexact.rb` (formula in this repository) |
| Scoop | `scoop install packaging/scoop/rexact.json` |
| winget | manifest in `packaging/winget/` (submit with `wingetcreate`) |
| npm (Node, WebAssembly) | `npm install rexact-regex` |
| Python | `pip install rexact` (needs the binary on `PATH`, or `REXACT_BIN`) |
| Browser | build with `scripts/build-web.ps1`, then `python -m http.server --directory web` |

Reference-engine helpers for `--cross-check`: see [HELPERS.md](HELPERS.md).
Shell completions: `rexact completions bash|zsh|fish|powershell`. Man page: `rexact completions man`.
