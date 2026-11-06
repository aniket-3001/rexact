# Build the WebAssembly module and copy it into the npm package and the playground.
$env:Path = "D:\Aniket\rust\.cargo\bin;$env:Path"
Set-Location (Split-Path -Parent $PSScriptRoot)
cargo build -p rexact-wasm --target wasm32-unknown-unknown --release
Copy-Item target\wasm32-unknown-unknown\release\rexact_wasm.wasm npm\rexact\rexact.wasm -Force
Copy-Item target\wasm32-unknown-unknown\release\rexact_wasm.wasm web\rexact.wasm -Force
"built: npm/rexact/rexact.wasm and web/rexact.wasm"
