#!/usr/bin/env bash
# The files the AppImage and the Flatpak carry, from a release build.
# Usage, from the repository root: bash scripts/package/linux-payload.sh <folder>
set -euo pipefail
out=$1
rm -rf "$out"
mkdir -p "$out"
cp target/release/phoecord target/release/phoecord-installer target/release/libphoecord_loader.so "$out/"
cp LICENSE NOTICE docs/TERMS.md docs/TERMS.ru.md docs/TERMS.ja.md "$out/"
cp -R LICENSES "$out/"
cp packaging/linux/unpack.sh "$out/"
chmod 755 "$out/unpack.sh"
