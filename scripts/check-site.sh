#!/usr/bin/env bash
# Builds the website of an invented family from the default template, with the pramen of target/debug.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
pramen() { target/debug/pramen --project "$folder/project" "$@"; }
# Only a person can make something public. Here that is whoever started this script, not a detected agent.
unset CLAUDECODE GEMINI_CLI CURSOR_AGENT PRAMEN_AGENT

cargo build --locked -p pramen-cli
mkdir "$folder/project"
base64 --decode >"$folder/smithy.png" <<<'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='
pramen init --title 'Novák of Lhota'
pramen add "$folder/smithy.png" --title 'The smithy'
pramen apply crates/pramen-site/tests/novak.json --reason 'An invented family'
pramen root P1
pramen site new "$folder/site"

export ASTRO_TELEMETRY_DISABLED=1
cd "$folder/site"
npm ci --no-audit --no-fund
npm run check
npm run build
for page in index tree/index people/p2/index records/r1/index stories/t1/index gallery/index places/g1/index research/index; do
    test -s "dist/$page.html" || { echo "dist/$page.html was not built" >&2; exit 1; }
done
test -s dist/media/f1.jpg || { echo 'the picture was not exported' >&2; exit 1; }
grep -q 'The family keeps the record of this' dist/people/p2/index.html || { echo 'proof that the family keeps is not mentioned' >&2; exit 1; }
# Everything about the one who is alive, and what the family keeps, says `secret`.
if grep -rliE 'secret|Tomáš|1960' dist data; then
    echo 'the files above tell what is private' >&2
    exit 1
fi
