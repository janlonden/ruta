#!/bin/sh
# Builds the release binary and wraps it in target/release/Ruta.app with the bundle
# identifier io.github.janlonden.ruta, signed ad hoc. macOS posts notifications only for an app bundle,
# as docs/adr/0003-a-local-app-bundle-for-notifications-on-macos.md says.
#
# Usage: macos/bundle.sh [binary]
#
# Given a binary, such as the Apple Silicon or the Intel build of the release workflow, the
# script wraps that binary and builds nothing.
set -eu

# The script makes the path absolute before it changes folder, because after the `cd` a
# relative path would name a file in the repo's folder, not in the caller's.
binary=''
if [ $# -gt 0 ]; then
    binary="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
fi

cd "$(dirname "$0")/.."

# The script writes the new binary over the one in the bundle, which ends a Ruta that runs from
# it, with every terminal and the programs in them.
app=target/release/Ruta.app
running=$(pgrep -f "^$PWD/$app/Contents/MacOS/ruta" || true)
if [ -n "$running" ]; then
    echo "bundle.sh: Ruta runs from $app (pid $running). Quit it first, because a rebuild ends it and the terminals in it." >&2
    exit 1
fi

if [ -z "$binary" ]; then
    cargo build --release
    binary=target/release/ruta
fi

# The script writes over the bundle in place, so a rebuild keeps the folder that macOS knows.
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp macos/Info.plist "$app/Contents/Info.plist"
cp "$binary" "$app/Contents/MacOS/ruta"

# iconutil wants ten files under fixed names: five sizes, and each one again with double
# the pixels. They come from macos/icon.png and not from macos/icon.svg, because sips
# leaves out the shadow of the SVG file. The folder starts empty, because sips skips a
# missing file without an error, and iconutil would then pack the files of an earlier run.
iconset=target/release/Ruta.iconset
rm -rf "$iconset"
mkdir -p "$iconset"
scale() {
    sips -z "$1" "$1" macos/icon.png --out "$iconset/icon_$2.png" >/dev/null
}
for size in 16 32 128 256 512; do
    scale "$size" "${size}x${size}"
    scale "$((size * 2))" "${size}x${size}@2x"
done
iconutil -c icns -o "$app/Contents/Resources/Ruta.icns" "$iconset"

codesign --force -s - "$app"
# Writing files inside Contents leaves the date of the bundle's folder as it was, and a new
# date is the common way to make the Dock and Finder read the icon again.
touch "$app"

echo "open $app"
