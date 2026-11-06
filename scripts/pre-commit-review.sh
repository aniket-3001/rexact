#!/bin/sh
# Runs `rexact review HEAD <staged tree>`; exits non-zero on a policy violation.
set -e
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git checkout-index -a --prefix="$tmp/"
git rev-parse --verify -q HEAD >/dev/null || exit 0   # first commit: nothing to compare
rexact review HEAD "$tmp"
