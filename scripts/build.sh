#!/usr/bin/env bash
# Builds target/release/pramen with the web UI inside.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if ! command -v trunk >/dev/null; then
    echo 'trunk is needed to build the web UI: install version 0.22, see https://trunkrs.dev' >&2
    exit 1
fi

(cd crates/pramen-web && trunk build --release)
cargo build --release --locked -p pramen-cli --features embed-web
echo "Built $(pwd)/target/release/pramen"
