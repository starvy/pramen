#!/usr/bin/env bash
# Runs what CI runs. Parts whose tool is not installed are skipped and listed at the end.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

skipped=()
step() {
    printf '\n== %s\n' "$*"
    "$@"
}

step cargo fmt --all --check
step cargo clippy --all-targets -- -D warnings
step cargo test

# pramen-web targets wasm32, so the commands above leave it out. Its logic is tested without a browser.
step cargo test -p pramen-web
step cargo clippy -p pramen-web --target wasm32-unknown-unknown -- -D warnings
if command -v trunk >/dev/null; then
    (cd crates/pramen-web && step trunk build --release)
else
    skipped+=("web build: install trunk 0.22, see https://trunkrs.dev")
fi

if [[ $(node --version 2>/dev/null) =~ ^v(2[4-9]|[3-9][0-9])\. ]]; then
    step scripts/check-site.sh
else
    skipped+=("website template: install Node 24")
fi

if command -v cargo-deny >/dev/null; then
    step cargo deny check
else
    skipped+=("licences and advisories: cargo install --locked cargo-deny")
fi

echo
if ((${#skipped[@]})); then
    printf 'SKIPPED %s\n' "${skipped[@]}"
    echo 'Everything else passed.'
else
    echo 'All checks passed.'
fi
