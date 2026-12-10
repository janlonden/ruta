#!/bin/sh
# Tests install.sh on each machine: which archive it asks for, the error it stops with, and
# what it installs. The script runs with fake `uname`, `sysctl` and `curl` first on PATH. The
# fake curl writes each URL it was asked for to a file. In the archive cases it then fails, so
# the script stops before it installs anything. In the install cases it serves a small archive
# of the test and the archive's checksum.
#
# Every case runs a copy of install.sh whose /Applications is a folder of the test, and HOME
# and the XDG folders are folders of the test too, so no case writes outside the test's folder.
#
# Usage: ./install-test.sh   (check.sh's mac part and check.yml's macOS and Linux jobs run it)
set -u

cd "$(dirname "$0")"
fakes=$(mktemp -d)
trap 'chmod -R u+w "$fakes"; rm -rf "$fakes"' EXIT
failed=0

# A copy that still named /Applications would install there, so the test stops when the line
# it replaces is missing or the copy names /Applications anywhere else.
applications=$fakes/Applications
mkdir "$applications"
sed "s|^    applications=/Applications\$|    applications=$applications|" install.sh >"$fakes/install.sh"
if ! grep -q "^    applications=$applications\$" "$fakes/install.sh" ||
    grep -q '=/Applications' "$fakes/install.sh"; then
    echo "install-test: install.sh doesn't set 'applications=/Applications' on one line of its own, so the test can't replace it" >&2
    exit 1
fi

# `uname -s` prints $FAKE_KERNEL and `uname -m` prints $FAKE_MACHINE.
cat >"$fakes/uname" <<'EOF'
#!/bin/sh
case ${1:-} in
-m) echo "$FAKE_MACHINE" ;;
*) echo "$FAKE_KERNEL" ;;
esac
EOF
# `sysctl -n hw.optional.arm64` prints $FAKE_ARM64. With $FAKE_ARM64 empty it fails as on a
# Mac that lacks the key.
cat >"$fakes/sysctl" <<'EOF'
#!/bin/sh
[ "$*" = "-n hw.optional.arm64" ] || { echo "sysctl: the fake knows only -n hw.optional.arm64" >&2; exit 2; }
[ -n "$FAKE_ARM64" ] || { echo "sysctl: unknown oid 'hw.optional.arm64'" >&2; exit 1; }
echo "$FAKE_ARM64"
EOF
# With $FAKE_SERVED set, the file of the URL's name in that folder is the download.
cat >"$fakes/curl" <<'EOF'
#!/bin/sh
while [ $# -gt 0 ]; do
    case $1 in
    -o) out=$2 && shift ;;
    *) url=$1 ;;
    esac
    shift
done
echo "$url" >>"$FAKES/urls"
served=${FAKE_SERVED:-}/${url##*/}
[ -n "${FAKE_SERVED:-}" ] && [ -f "$served" ] || exit 22
cp "$served" "$out"
EOF
chmod +x "$fakes/uname" "$fakes/sysctl" "$fakes/curl"

# The archives hold a file in the place of the release's binary, and each has a checksum file
# in the layout of release.yml's.
served=$fakes/served
mkdir -p "$served" "$fakes/linux"
for arch in arm64 x86_64; do
    mkdir -p "$fakes/macos-$arch/Ruta.app/Contents/MacOS"
    echo "the $arch app's binary" >"$fakes/macos-$arch/Ruta.app/Contents/MacOS/ruta"
    tar -cJf "$served/ruta-macos-$arch.tar.xz" -C "$fakes/macos-$arch" Ruta.app
done
echo "the Linux binary" >"$fakes/linux/ruta"
tar -czf "$served/ruta-linux-x86_64.tar.gz" -C "$fakes/linux" ruta
tar -czf "$served/ruta-linux-aarch64.tar.gz" -C "$fakes/linux" ruta
for archive in "$served"/*.tar.*; do
    if command -v sha256sum >/dev/null 2>&1; then
        hash=$(sha256sum "$archive" | cut -d ' ' -f 1)
    else
        hash=$(shasum -a 256 "$archive" | cut -d ' ' -f 1)
    fi
    echo "$hash  ${archive##*/}" >"$archive.sha256"
done

# run_install <uname -s> <uname -m> <hw.optional.arm64> [<served folder>]
# Runs the copy of install.sh as on a machine with this `uname -s`, `uname -m` and
# `sysctl -n hw.optional.arm64`, where '' stands for a machine without the key, with a new
# HOME at $home whose XDG_BIN_HOME is $home/bin and XDG_DATA_HOME is $home/data. Sets $asked to
# the first archive it asked curl for, $error to what it printed on stderr and $status to its
# exit status.
run_install() {
    rm -f "$fakes/urls"
    home=$(mktemp -d "$fakes/home.XXXXXX")
    error=$(FAKES=$fakes FAKE_SERVED=${4:-} FAKE_KERNEL=$1 FAKE_MACHINE=$2 FAKE_ARM64=$3 HOME=$home \
        XDG_BIN_HOME=$home/bin XDG_DATA_HOME=$home/data PATH="$fakes:$PATH" \
        sh "$fakes/install.sh" 2>&1 >/dev/null)
    status=$?
    asked=$(head -n 1 "$fakes/urls" 2>/dev/null)
    asked=${asked##*/}
}

# expect_archive <case> <uname -s> <uname -m> <hw.optional.arm64> <archive>
expect_archive() {
    run_install "$2" "$3" "$4"
    if [ "$asked" != "$5" ]; then
        echo "install-test: $1: asked for '$asked', expected '$5'. stderr: $error" >&2
        failed=1
    fi
}

# expect_error <case> <uname -s> <uname -m> <hw.optional.arm64> <part of the error>
expect_error() {
    run_install "$2" "$3" "$4"
    case $error in
    *"$5"*) [ -z "$asked" ] || {
        echo "install-test: $1: asked for '$asked', expected no download" >&2
        failed=1
    } ;;
    *)
        echo "install-test: $1: printed '$error', expected '$5'" >&2
        failed=1
        ;;
    esac
}

# expect_install <case> <uname -s> <uname -m> <hw.optional.arm64>
# Runs install.sh with curl serving the archives, and expects it to succeed.
expect_install() {
    case_name=$1
    run_install "$2" "$3" "$4" "$served"
    if [ "$status" != 0 ]; then
        echo "install-test: $case_name: exited with $status. stderr: $error" >&2
        failed=1
    fi
}

# expect_file <path> <a line of the file>
# Checks a file of the install case that ran last.
expect_file() {
    if ! grep -qxF "$2" "$1" 2>/dev/null; then
        echo "install-test: $case_name: $1 doesn't have the line '$2'. stderr: $error" >&2
        failed=1
    fi
}

# ADR 0014 says why sysctl and not `uname -m` picks the macOS archive.
expect_archive "macOS on Apple Silicon" Darwin arm64 1 ruta-macos-arm64.tar.xz
expect_archive "macOS on Apple Silicon under Rosetta" Darwin x86_64 1 ruta-macos-arm64.tar.xz
expect_archive "macOS on Intel" Darwin x86_64 '' ruta-macos-x86_64.tar.xz
expect_archive "macOS on Intel with hw.optional.arm64 at 0" Darwin x86_64 0 ruta-macos-x86_64.tar.xz
expect_error "FreeBSD" FreeBSD amd64 '' "releases exist only for macOS and Linux."
expect_archive "Linux on x86_64" Linux x86_64 '' ruta-linux-x86_64.tar.gz
expect_archive "Linux on aarch64" Linux aarch64 '' ruta-linux-aarch64.tar.gz
expect_archive "Linux on arm64" Linux arm64 '' ruta-linux-aarch64.tar.gz
expect_error "Linux on riscv64" Linux riscv64 '' "docs/install.md says how to build Ruta from source."

expect_install "install on Apple Silicon" Darwin arm64 1
expect_file "$applications/Ruta.app/Contents/MacOS/ruta" "the arm64 app's binary"

rm -rf "$applications/Ruta.app"
chmod a-w "$applications"
expect_install "install on Intel without a writable /Applications" Darwin x86_64 ''
expect_file "$home/Applications/Ruta.app/Contents/MacOS/ruta" "the x86_64 app's binary"
chmod u+w "$applications"

expect_install "install on Linux" Linux aarch64 ''
expect_file "$home/bin/ruta" "the Linux binary"
[ -x "$home/bin/ruta" ] || {
    echo "install-test: $case_name: $home/bin/ruta can't run" >&2
    failed=1
}
expect_file "$home/data/applications/ruta.desktop" "Exec=\"$home/bin/ruta\""

if [ "$failed" = 0 ]; then
    echo "install-test: ok"
fi
exit "$failed"
