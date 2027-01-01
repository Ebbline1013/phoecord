#!/bin/sh
# Copy PhoeCord's files out of an AppImage or a Flatpak into the user's data folder, where they run
# from: the autostart service, the shortcuts and the loader Discord is started with all need paths
# that stay, and neither an AppImage's mount nor a Flatpak's /app is one.
# Usage: unpack.sh <folder with the files> <folder to copy them to>
set -eu
from=$1
to=$2
mkdir -p "$to/LICENSES"
# A file that is there already and the same is left alone; a changed one is put in place by a
# rename, so a running PhoeCord keeps its old file instead of stopping the copy.
put() {
    # A missing payload file is a broken package, not a file to skip quietly:
    # the entry points would then run a stale copy or fail with no reason.
    [ -f "$from/$1" ] || { echo "unpack: $from/$1 is missing" >&2; return 1; }
    if cmp -s "$from/$1" "$to/$1"; then return 0; fi
    cp "$from/$1" "$to/$1.$$"
    chmod "$2" "$to/$1.$$"
    mv -f "$to/$1.$$" "$to/$1"
}
put phoecord 755
put phoecord-installer 755
put libphoecord_loader.so 755
for f in LICENSE NOTICE TERMS.md TERMS.ru.md TERMS.ja.md; do put "$f" 644; done
for f in "$from"/LICENSES/*; do
    [ -f "$f" ] && put "LICENSES/${f##*/}" 644
done
