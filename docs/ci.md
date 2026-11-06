# Using Rexact in CI

## GitHub Action
```yaml
- uses: actions/checkout@v4
  with: { fetch-depth: 0 }
- uses: aniket-3001/rexact@main
  with: { base: origin/main, policy: rexact.toml, format: markdown }
```
Inputs: `base`, `policy`, `format`, `fail-on`, `paths`. Outputs: `verdict`, `report-path`, `changed`, `new-risk`.

## pre-commit
```yaml
repos:
  - repo: https://github.com/aniket-3001/rexact
    rev: main
    hooks: [{ id: rexact-review }]
```
The hook compares the staged tree with `HEAD` and needs `rexact` on `PATH`.

## Any other CI
Run `rexact review <base-rev> <head-rev-or-dir> --policy rexact.toml --format sarif`.

| Exit | Meaning |
|---|---|
| 0 | No policy violation |
| 1 | Policy violation (new risk above `max_class`, forbidden change class) |
| 3 | Bad configuration or usage (e.g. `RX-C002` ignore without reason) |
| 6 | Unknown revision or unreadable path (`RX-I003`, `RX-I001`) |
