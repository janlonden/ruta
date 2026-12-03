#!/bin/sh
# Makes the images of the README and the site: one still per feature in light and in dark mode,
# at scale 2, with the macOS window frame, buttons and shadow drawn around each, and the share
# image. With --gif it makes the GIF too, which runs the user's Claude Code and counts against
# their Claude plan. It runs on macOS, because the images show macOS, and needs Swift from the
# Xcode Command Line Tools, and ffmpeg for the GIF.
#
#     site/shots.sh [--gif] [output folder]
#
# The output folder is site/shots by default, which git ignores. The stills without the frame
# go to its folder raw, and the frames of the GIF to its folder gif.
set -eu

gif=false
if [ "${1:-}" = --gif ]; then
    gif=true
    shift
fi
root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/site/shots}
mkdir -p "$out"
# Cargo runs the test in the crate's folder, so the test gets an absolute path.
out=$(cd "$out" && pwd)
raw=$out/raw
rm -rf "$raw"
rm -f "$out"/*-light.png "$out"/*-dark.png "$out"/share.png
mkdir -p "$raw"

# Claude Code in the GIF finds the user's login and state through the real home.
real_home=$HOME
# Each test writes the sample repo into HOME, so HOME is a scratch folder, and the toolbar shows
# the repo as ~/code/lantern. Cargo and rustup keep the user's own folders.
# Ruta compares HOME with the repo's resolved path, and macOS's temp folder lies behind the
# link /var.
homes=
trap 'rm -rf $homes' EXIT
shots() {
    home=$(cd "$(mktemp -d)" && pwd -P)
    homes="$homes $home"
    CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} \
        HOME=$home GIT_CONFIG_NOSYSTEM=1 RUTA_SHOTS=$1 RUTA_REAL_HOME=$real_home \
        cargo test --manifest-path "$root/Cargo.toml" --lib -- --ignored --exact "$2"
}

shots "$raw" window::tests::shots::stills
swift "$root/site/compose.swift" "$raw" "$out"
swift "$root/site/share.swift" "$root/macos/icon.png" "$out/grid-dark.png" "$out/share.png"
ls "$out"/*.png

if $gif; then
    frames=$out/gif
    rm -rf "$frames"
    mkdir -p "$frames/raw"
    shots "$frames/raw" window::tests::shots::gif::gif
    swift "$root/site/compose.swift" "$frames/raw" "$frames" gif
    # frames.tsv gives each frame's ticks at 15 frames per second. The concat demuxer takes
    # the last frame's duration only when the frame is listed once more.
    awk -v dir="$frames" '
        { printf "file '\''%s/%s-dark.png'\''\nduration %.6f\n", dir, $1, $2 / 15; last = $1 }
        END { printf "file '\''%s/%s-dark.png'\''\n", dir, last }
    ' "$frames/raw/frames.tsv" >"$frames/list.txt"
    # Each frame keeps its own length, so a frame where nothing moves is written once. The
    # palette comes from the whole GIF, and only the rectangle that changes is dithered again,
    # which keeps the file small.
    ffmpeg -loglevel error -y -f concat -safe 0 -i "$frames/list.txt" \
        -vf "scale=960:-1:flags=lanczos,format=rgb24,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle" \
        -fps_mode passthrough -loop 0 "$out/ruta.gif"
    seconds=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$out/ruta.gif")
    bytes=$(wc -c <"$out/ruta.gif" | tr -d ' ')
    echo "$out/ruta.gif: $seconds s, $((bytes / 1024)) KB"
    if [ "$bytes" -ge 8000000 ]; then
        echo "The GIF is over 8 MB." >&2
        exit 1
    fi
fi
