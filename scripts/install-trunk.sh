#!/usr/bin/env bash
# For CI: puts what builds the web UI into ~/.local/bin, at pinned versions: trunk, and wasm-bindgen, which trunk
# would otherwise download itself, on ARM in a build that does not start where glibc is old.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

trunk=v0.22.3
bindgen=0.2.131
arch=$(uname -m)
case $arch in
    x86_64)
        trunk_sum=8c2ace46d7aac385096fee7e6905047a6b449b7917031f2b91e9a1caf437b827
        bindgen_sum=98086fb6ceb07d67906c476c7d1ea86fa1a0c6b8ccf5d1023acdaf7088fec862
        ;;
    aarch64)
        trunk_sum=019e6cf750622bdf6c3e56da1d0913ac63cf0a303a532aa46ad9d61c1b9252a0
        bindgen_sum=7fee020e871fe4dc66dbda572e7a12f3d7d8178e026f7f287802d0c44daf5b42
        ;;
    *) echo "no checksums for $arch" >&2; exit 1 ;;
esac
if ! grep -A 1 '^name = "wasm-bindgen"$' Cargo.lock | grep -qxF "version = \"$bindgen\""; then
    echo "wasm-bindgen in Cargo.lock is not $bindgen; update the version and the checksums here" >&2
    exit 1
fi

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
mkdir -p "$HOME/.local/bin"

# get URL CHECKSUM TAR_ARGUMENTS…
get() {
    curl --fail --silent --show-error --location --output "$folder/archive" "$1"
    echo "$2  $folder/archive" | sha256sum --check
    tar -xzf "$folder/archive" -C "$HOME/.local/bin" "${@:3}"
}
get "https://github.com/trunk-rs/trunk/releases/download/$trunk/trunk-$arch-unknown-linux-musl.tar.gz" "$trunk_sum" trunk
name=wasm-bindgen-$bindgen-$arch-unknown-linux-musl
get "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$bindgen/$name.tar.gz" "$bindgen_sum" \
    --strip-components=1 "$name/wasm-bindgen"
