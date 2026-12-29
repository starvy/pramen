#!/usr/bin/env bash
# For CI: puts the pinned trunk, which builds the web UI, into ~/.local/bin.
set -euo pipefail

version=v0.22.3
arch=$(uname -m)
case $arch in
    x86_64) sum=8c2ace46d7aac385096fee7e6905047a6b449b7917031f2b91e9a1caf437b827 ;;
    aarch64) sum=019e6cf750622bdf6c3e56da1d0913ac63cf0a303a532aa46ad9d61c1b9252a0 ;;
    *) echo "no checksum for trunk on $arch" >&2; exit 1 ;;
esac

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
# The build with musl also runs where glibc is old.
curl --fail --silent --show-error --location --output "$folder/trunk.tar.gz" \
    "https://github.com/trunk-rs/trunk/releases/download/$version/trunk-$arch-unknown-linux-musl.tar.gz"
echo "$sum  $folder/trunk.tar.gz" | sha256sum --check
mkdir -p "$HOME/.local/bin"
tar -xzf "$folder/trunk.tar.gz" -C "$HOME/.local/bin" trunk
