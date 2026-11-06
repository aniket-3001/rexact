PY ?= python

.PHONY: test claims lint fmt independence

test: fmt-check lint independence claims
	cargo test --workspace

fmt-check:
	cargo fmt --all -- --check

fmt:
	cargo fmt --all

lint:
	cargo clippy --workspace --all-targets -- -D warnings

independence:
	$(PY) scripts/check_independence.py

claims:
	$(PY) scripts/claims.py
