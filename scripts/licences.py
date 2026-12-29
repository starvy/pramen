#!/usr/bin/env python3
"""Prints the licences of everything compiled into the program, which most of them ask for."""

import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LICENCE = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)", re.IGNORECASE)


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def compiled(*args):
    """Name and version of every crate that ends up in a binary, without build tools and tests."""
    tree = cargo("tree", "--locked", "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}", *args)
    return {tuple(line.split()[:2]) for line in tree.splitlines() if line}


wanted = compiled("-p", "pramen-cli", "--features", "embed-web")
wanted |= compiled("-p", "pramen-web", "--target", "wasm32-unknown-unknown")

texts = {}
silent = []
for package in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]:
    name = f"{package['name']} {package['version']}"
    if (package["name"], "v" + package["version"]) not in wanted:
        continue
    folder = Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and LICENCE.match(f.name))
    if not files and package["source"]:
        silent.append(f"{name}: {package['license']}, {package['repository'] or 'no address'}")
    for file in files:
        texts.setdefault(file.read_text(errors="replace").strip(), []).append(name)
for file in sorted((ROOT / "crates/pramen-web/assets/fonts").glob("LICENSE-*")):
    texts.setdefault(file.read_text().strip(), []).append(f"font {file.stem.removeprefix('LICENSE-')}")

print("pramen contains the following works of others.\n")
for text, names in sorted(texts.items(), key=lambda item: item[1]):
    print("=" * 80, ", ".join(sorted(set(names))), "", text, "", sep="\n")
if silent:
    print("=" * 80, "These name their licence, but come without its text:", "", *sorted(silent), sep="\n")
