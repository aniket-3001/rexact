# Reference-engine helpers

`rexact --cross-check` and `rexact redos --verify` compare results with the real engines. Node and Python
are used when installed. Go's `regexp`, the Rust `regex` crate, the PCRE2 library and `java.util.regex`
are driven through small helper programs from `oracle/`.

1. Download `rexact-helpers-<platform>.tar.gz` from the release and unpack it somewhere.
2. Set `REXACT_HELPER_DIR` to that folder:
   - bash: `export REXACT_HELPER_DIR=$HOME/rexact-helpers`
   - PowerShell: `$env:REXACT_HELPER_DIR = "$HOME\rexact-helpers"`
3. `rexact equiv a b --cross-check` now lists every engine it could run. The Java helper needs a JVM on `PATH`.

Pattern text is passed to the helpers as data on standard input, never as a command line (NFR-S03).
