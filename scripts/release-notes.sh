#!/usr/bin/env bash
# Prints what the changelog says about a version, given as the tag `v0.1.0`. Fails unless the tag, the
# workspace and the changelog agree.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

tag=${1:?usage: scripts/release-notes.sh v0.1.0}
version=$(sed -n '/^\[workspace.package\]/,/^$/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
if [[ $tag != "v$version" ]]; then
    echo "the tag is $tag, but the version in Cargo.toml is $version; the tag has to be v$version" >&2
    exit 1
fi
notes=$(awk -v heading="## [$version]" '/^## /{on = index($0, heading) == 1; next} /^\[/{on = 0} on' CHANGELOG.md)
if [[ -z ${notes//[[:space:]]/} ]]; then
    echo "CHANGELOG.md has nothing under \`## [$version]\`; rename \`Unreleased\` and add the date" >&2
    exit 1
fi
echo "$notes"
