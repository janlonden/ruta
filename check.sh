#!/bin/sh
# Runs on the Mac what .github/workflows/check.yml runs on macOS, Linux and Windows: the gate of
# docs/rust-standards.md on the Mac, the same gate in the Linux container of linux/README.md,
# and clippy for the Windows target. Run it before a push to main and before a release, because
# CI's job logs are readable only when signed in to GitHub.
#
# The Windows part only compiles and lints. The Windows tests run in CI alone.
#
# Usage: ./check.sh [mac] [linux] [windows]   (no argument runs all three)
set -u

cd "$(dirname "$0")"
parts=${*:-mac linux windows}
failed=''

mac() {
    ./install-test.sh &&
        cargo fmt --check &&
        cargo clippy --locked --all-targets -- -D warnings &&
        cargo test --locked
}

linux() {
    if ! docker info >/dev/null 2>&1; then
        echo "check: Docker isn't running, so the Linux part can't run." >&2
        return 1
    fi
    docker image inspect ruta-linux >/dev/null 2>&1 || docker build -t ruta-linux linux || return 1
    # A name of its own, because linux/run.sh names the container ruta-linux by default, and
    # another session may be using that one.
    RUTA_CONTAINER="ruta-check-$$" linux/run.sh sh -c \
        'cargo clippy --locked --all-targets -- -D warnings && cargo test --locked'
}

windows() {
    rustup target list --installed | grep -qx x86_64-pc-windows-msvc ||
        rustup target add x86_64-pc-windows-msvc || return 1
    # embed-resource in GPUI's build script calls llvm-rc, which the Mac lacks. The stand-in
    # passes its probe and writes an empty resource file, which is enough for clippy.
    rc=target/check-sh/llvm-rc
    mkdir -p "${rc%/*}"
    cat >"$rc" <<'EOF'
#!/bin/sh
# embed-resource probes with `-V /?` and looks for "Resource Converter" and /no-preprocess.
for arg; do
    [ "$arg" = '/?' ] && { echo 'Resource Converter /no-preprocess'; exit 0; }
done
while [ $# -gt 0 ]; do
    [ "$1" = /fo ] && [ $# -gt 1 ] && : >"$2"
    shift
done
EOF
    chmod +x "$rc"
    RC_x86_64_pc_windows_msvc="$PWD/$rc" \
        cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
}

for part in $parts; do
    case $part in
    mac | linux | windows) ;;
    *)
        echo "check: unknown part $part, use mac, linux or windows" >&2
        exit 2
        ;;
    esac
    echo "check: $part"
    $part || failed="$failed $part"
done

if [ -n "$failed" ]; then
    echo "check: failed:$failed"
    exit 1
fi
echo "check: ok ($parts)"
