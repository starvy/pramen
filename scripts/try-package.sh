#!/usr/bin/env bash
# Tries the pramen that is installed: version, a project, the web UI and the website template inside the program.
set -euo pipefail

folder=$(mktemp -d)
trap 'kill "${server:-}" 2>/dev/null || true; rm -rf "$folder"' EXIT
cd "$folder"

pramen --version
mkdir novak && cd novak
pramen init --title 'Novák of Lhota'
echo '[{"op": "create", "kind": "person", "data": {"name": "Jan Novák", "living": false}}]' |
    pramen apply --reason 'A first ancestor' -
pramen find nowak | grep 'Jan Novák'
pramen root P1
pramen site new ../site
test -s ../site/src/pages/index.astro

pramen serve --port 4799 >../serve.log &
server=$!
for _ in {1..50}; do grep -qs http ../serve.log && break; sleep 0.1; done
# The link it prints signs in, as it does in a browser.
link=$(grep -o 'http://[^ ]*' ../serve.log | head -n 1)
page() { curl --fail --silent --show-error --location --cookie-jar ../cookies --cookie ../cookies "$@"; }
wasm=$(page "$link" | grep -o 'pramen-web[^"]*_bg\.wasm' | head -n 1)
page --output ../ui.wasm "http://127.0.0.1:4799/$wasm"
[[ $(head -c 4 ../ui.wasm | tr -d '\0') == asm ]] || { echo 'the web UI is missing' >&2; exit 1; }
share=$(dirname "$(command -v pramen)")/../share
test -s "$share/bash-completion/completions/pramen"
test -s "$share/man/man1/pramen.1.gz" || echo 'no man page; minimal systems leave them out'
echo 'The package works.'
