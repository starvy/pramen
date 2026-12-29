#!/bin/sh
# Installs the newest pramen into ~/.local, or into $PREFIX. PRAMEN_VERSION=v0.1.0 picks another version.
set -eu

repo=https://github.com/starvy/pramen
prefix=${PREFIX:-$HOME/.local}

fail() {
    echo "pramen: $*" >&2
    exit 1
}

main() {
    [ "$(uname -s)" = Linux ] || fail "there are only packages for Linux yet; see $repo#install"
    machine=$(uname -m)
    case $machine in
        x86_64 | aarch64) ;;
        *) fail "there is no package for $machine; see $repo/blob/main/docs/guide.md#from-source" ;;
    esac
    for tool in curl tar sha256sum; do
        command -v "$tool" >/dev/null || fail "this needs $tool"
    done

    version=${PRAMEN_VERSION:-}
    if [ -z "$version" ]; then
        # The newest release is where this address leads.
        newest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || fail "GitHub does not answer"
        version=${newest##*/}
    fi
    case $version in
        v[0-9]*) ;;
        *) fail "there is no release yet" ;;
    esac
    name=pramen-${version#v}-$machine-linux.tar.gz
    from=${PRAMEN_DOWNLOADS:-$repo/releases/download/$version}

    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    echo "Downloading pramen $version …"
    curl -fsSL -o "$folder/$name" "$from/$name" || fail "$from/$name is not there"
    curl -fsSL -o "$folder/SHA256SUMS" "$from/SHA256SUMS" || fail "the checksums are not there"
    (cd "$folder" && grep -F "  $name" SHA256SUMS | sha256sum -c - >/dev/null 2>&1) || fail "the download is damaged, nothing was installed"

    mkdir -p "$prefix"
    tar -xzf "$folder/$name" -C "$prefix" --strip-components=1
    "$prefix/bin/pramen" --version | head -n 1
    case :$PATH: in
        *":$prefix/bin:"*) echo "Installed. Start with: pramen init --title \"My family\"" ;;
        *) echo "Installed. Add $prefix/bin to your PATH, then start with: pramen init --title \"My family\"" ;;
    esac
}

# Only after everything arrived, so that a broken download runs nothing.
main
