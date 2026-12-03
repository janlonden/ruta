#!/bin/sh
# Makes the images of the README and the site: one still per feature in light and in dark mode,
# at scale 2, with the macOS window frame, buttons and shadow drawn around each, and the share
# image. It runs on macOS, because the images show macOS, and needs Swift from the Xcode Command
# Line Tools.
#
#     site/shots.sh [output folder]
#
# The output folder is site/shots by default, which git ignores. The stills without the frame
# go to its folder raw.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/site/shots}
mkdir -p "$out"
# Cargo runs the test in the crate's folder, so the test gets an absolute path.
out=$(cd "$out" && pwd)
raw=$out/raw
rm -rf "$raw"
rm -f "$out"/*-light.png "$out"/*-dark.png "$out"/share.png
mkdir -p "$raw"

# The test writes the sample repo into HOME, so HOME is a scratch folder, and the toolbar shows
# the repo as ~/code/lantern. Cargo and rustup keep the user's own folders.
# Ruta compares HOME with the repo's resolved path, and macOS's temp folder lies behind the
# link /var.
home=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$home"' EXIT
CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} \
    HOME=$home GIT_CONFIG_NOSYSTEM=1 RUTA_SHOTS=$raw \
    cargo test --manifest-path "$root/Cargo.toml" --lib -- --ignored --exact \
    window::tests::shots::stills

swift "$root/site/compose.swift" "$raw" "$out"
swift "$root/site/share.swift" "$root/macos/icon.png" "$out/grid-dark.png" "$out/share.png"
ls "$out"/*.png
