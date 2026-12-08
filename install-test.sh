#!/bin/sh
# Tests which archive install.sh asks for on each platform, or how it refuses one. It runs
# install.sh with fake uname, sysctl and curl first on PATH. The fake curl records the URL
# it was asked for and fails, so install.sh stops before it installs anything.
#
# Usage: ./install-test.sh
set -u

cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin" "$work/home"

cat >"$work/bin/uname" <<'EOF'
#!/bin/sh
case ${1:-} in
-m) echo "$FAKE_MACHINE" ;;
*) echo "$FAKE_SYSTEM" ;;
esac
EOF
cat >"$work/bin/sysctl" <<'EOF'
#!/bin/sh
echo "${FAKE_ARM64:-0}"
EOF
cat >"$work/bin/curl" <<'EOF'
#!/bin/sh
for arg; do url=$arg; done
echo "$url" >"$FAKE_CURL_LOG"
exit 22
EOF
chmod +x "$work/bin/uname" "$work/bin/sysctl" "$work/bin/curl"

failed=0

# Runs install.sh as on a machine whose `uname -s` prints $1 and `uname -m` prints $2.
run_install() {
    rm -f "$work/url" "$work/err"
    FAKE_SYSTEM=$1 FAKE_MACHINE=$2 FAKE_CURL_LOG="$work/url" HOME="$work/home" \
        PATH="$work/bin:$PATH" sh install.sh >/dev/null 2>"$work/err"
}

# expect_archive <uname -s> <uname -m> <archive>
expect_archive() {
    run_install "$1" "$2"
    url=$(cat "$work/url" 2>/dev/null)
    case $url in
    */"$3") echo "ok: $1 $2 asks for $3" ;;
    *)
        echo "FAILED: $1 $2 should ask for $3, asked for '${url}', said: $(cat "$work/err")"
        failed=1
        ;;
    esac
}

# expect_refusal <uname -s> <uname -m> <text of the error>
expect_refusal() {
    if run_install "$1" "$2"; then
        echo "FAILED: $1 $2 should fail, and install.sh exited with 0"
        failed=1
    elif [ -e "$work/url" ]; then
        echo "FAILED: $1 $2 should download nothing, and asked for $(cat "$work/url")"
        failed=1
    elif ! grep -qF "$3" "$work/err"; then
        echo "FAILED: $1 $2 should say '$3', and said: $(cat "$work/err")"
        failed=1
    else
        echo "ok: $1 $2 is refused"
    fi
}

expect_archive Linux x86_64 ruta-linux-x86_64.tar.gz
expect_archive Linux aarch64 ruta-linux-aarch64.tar.gz
expect_archive Linux arm64 ruta-linux-aarch64.tar.gz
expect_refusal Linux riscv64 "docs/install.md says how to build Ruta from source"

[ "$failed" = 0 ] || exit 1
echo "install-test: ok"
