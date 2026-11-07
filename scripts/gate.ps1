# Full quality gate (docs/11 section 4): format, lint, drift, claims, independence, tests.
# Prints a compact summary; use it before every commit.
$env:Path = "D:\Aniket\rust\.cargo\bin;$env:Path"
Set-Location (Split-Path -Parent $PSScriptRoot)
$ok = $true

cargo fmt --all -- --check 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { "FMT: needs cargo fmt"; $ok = $false } else { "fmt: ok" }

$c = cargo clippy --workspace --all-targets -- -D warnings 2>&1 | Out-String
$n = ([regex]::Matches($c, "(?m)^(error|warning)")).Count
if ($n -gt 0) { "CLIPPY: $n findings"; ($c -split "`n" | Select-String "^(error|warning)" -Context 0,6) -join "`n"; $ok = $false } else { "clippy: ok" }

python data/gen_unicode.py --check
if ($LASTEXITCODE -ne 0) { $ok = $false }
python scripts/claims.py
if ($LASTEXITCODE -ne 0) { $ok = $false }
python scripts/check_independence.py
if ($LASTEXITCODE -ne 0) { $ok = $false }

cargo build -p rexact-wasm --target wasm32-unknown-unknown --release 2>&1 | Out-Null
$env:REXACT_REQUIRE_WASM = "1"
$pyout = python -m unittest discover -s python/tests 2>&1 | Out-String
if ($LASTEXITCODE -ne 0) { "PYTHON BINDINGS TESTS FAILED"; $pyout; $ok = $false } else { "python bindings: ok" }
node vscode/test.js
if ($LASTEXITCODE -ne 0) { $ok = $false }
$o = cargo test --workspace 2>&1 | Out-String
$fail = ($o -split "`n" | Select-String "test result: FAILED|^error(\[|:)|panicked at")
$sum = ($o -split "`n" | Select-String "test result: ok\. (\d+) passed" | ForEach-Object { [int]$_.Matches[0].Groups[1].Value } | Measure-Object -Sum).Sum
if ($fail) { "TESTS FAILED:"; ($o -split "`n" | Select-String "test result: FAILED|^error(\[|:)|panicked at|^---- " -Context 0,5) -join "`n"; $ok = $false } else { "tests: $sum passed" }

if ($ok) { "GATE: PASS" } else { "GATE: FAIL"; exit 1 }
