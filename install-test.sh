#!/bin/sh
# Tests which archive install.sh asks for on each machine, or the error it stops with. The
# script runs with fake `uname` and `curl` first on PATH. The fake curl writes the URL
# it was asked for to a file and fails, so the script stops before it installs anything.
#
# Usage: ./install-test.sh   (check.sh's mac part and check.yml's macOS and Linux jobs run it)
set -u

cd "$(dirname "$0")"
fakes=$(mktemp -d)
trap 'rm -rf "$fakes"' EXIT
failed=0

# `uname -s` prints $FAKE_KERNEL and `uname -m` prints $FAKE_MACHINE.
cat >"$fakes/uname" <<'EOF'
#!/bin/sh
case ${1:-} in
-m) echo "$FAKE_MACHINE" ;;
*) echo "$FAKE_KERNEL" ;;
esac
EOF
cat >"$fakes/curl" <<'EOF'
#!/bin/sh
for arg; do url=$arg; done
echo "$url" >>"$FAKES/urls"
exit 22
EOF
chmod +x "$fakes/uname" "$fakes/curl"

# Runs install.sh as on a machine with this `uname -s` and `uname -m`, and
# sets $asked to the first archive it asked curl for and $error to what it printed on stderr.
run_install() {
    rm -f "$fakes/urls"
    error=$(FAKES=$fakes FAKE_KERNEL=$1 FAKE_MACHINE=$2 HOME=$fakes PATH="$fakes:$PATH" sh install.sh 2>&1 >/dev/null)
    asked=$(head -n 1 "$fakes/urls" 2>/dev/null)
    asked=${asked##*/}
}

# expect_archive <case> <uname -s> <uname -m> <archive>
expect_archive() {
    run_install "$2" "$3"
    if [ "$asked" != "$4" ]; then
        echo "install-test: $1: asked for '$asked', expected '$4'. stderr: $error" >&2
        failed=1
    fi
}

# expect_error <case> <uname -s> <uname -m> <part of the error>
expect_error() {
    run_install "$2" "$3"
    case $error in
    *"$4"*) [ -z "$asked" ] || {
        echo "install-test: $1: asked for '$asked', expected no download" >&2
        failed=1
    } ;;
    *)
        echo "install-test: $1: printed '$error', expected '$4'" >&2
        failed=1
        ;;
    esac
}

expect_archive "macOS" Darwin arm64 ruta-macos.tar.gz
expect_error "FreeBSD" FreeBSD amd64 "releases exist only for macOS and Linux."
expect_archive "Linux on x86_64" Linux x86_64 ruta-linux-x86_64.tar.gz
expect_archive "Linux on aarch64" Linux aarch64 ruta-linux-aarch64.tar.gz
expect_archive "Linux on arm64" Linux arm64 ruta-linux-aarch64.tar.gz
expect_error "Linux on riscv64" Linux riscv64 "docs/install.md says how to build Ruta from source."

if [ "$failed" = 0 ]; then
    echo "install-test: ok"
fi
exit "$failed"
