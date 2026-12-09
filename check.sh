#!/bin/sh
# Runs on the Mac what .github/workflows/check.yml runs on macOS, Linux and Windows: the gate of
# docs/rust-standards.md on the Mac, the same gate in the Linux container of linux/README.md,
# and clippy for the Windows target. Run it before a push to main and before a release, because
# CI's job logs are readable only when signed in to GitHub.
#
# The Windows part only compiles and lints. The Windows tests run in CI alone.
#
# Each `cargo test` stops after 15 minutes (test_minutes), so a test that hangs fails the gate.
# Only one Linux part runs at a time on the machine, because two links of the test binaries at
# once run Docker's VM out of memory. A second one waits and says for whose check.
#
# Usage: ./check.sh [mac] [linux] [windows]   (no argument runs all three)
set -u

cd "$(dirname "$0")"
parts=${*:-mac linux windows}
failed=''
test_minutes=15
linux_lock=${TMPDIR:-/tmp}/ruta-check-linux.lock

# Says which test hangs when `cargo test` on $1 ran out of time.
hang() {
    echo "check: cargo test on $1 ran longer than $test_minutes minutes and was stopped, so a test hangs." >&2
    echo "check: libtest names it above in a line \"test <name> has been running for over 60 seconds\"." >&2
}

# Runs `cargo test` on the Mac, and ends it with every process it started after test_minutes.
# macOS has no `timeout`, so perl starts the tests in a process group of their own and ends
# that group when its alarm rings.
mac_tests() {
    perl -e '
        my $seconds = shift;
        my $pid = fork // die "check: fork: $!\n";
        if (!$pid) { setpgrp; exec @ARGV or die "check: $ARGV[0]: $!\n" }
        my $stop = sub { kill "TERM", -$pid; sleep 2; kill "KILL", -$pid };
        $SIG{INT} = $SIG{TERM} = sub { $stop->(); exit 130 };
        $SIG{ALRM} = sub { $stop->(); exit 124 };
        alarm $seconds;
        waitpid $pid, 0;
        exit($? & 127 ? 128 + ($? & 127) : $? >> 8);
    ' "$((test_minutes * 60))" cargo test --locked
    status=$?
    [ "$status" -eq 124 ] && hang "the Mac"
    return "$status"
}

mac() {
    cargo fmt --check &&
        cargo clippy --locked --all-targets -- -D warnings &&
        cargo test --locked --no-run &&
        mac_tests &&
        ./install-test.sh
}

# Waits until no other check on the machine runs its Linux part, then holds the lock until
# this script ends. mkdir either makes the folder or fails, so only one check takes it.
lock_linux() {
    said=''
    until mkdir "$linux_lock" 2>/dev/null; do
        owner=$(cat "$linux_lock/owner" 2>/dev/null)
        pid=${owner%% *}
        if [ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null; then
            # The check that took the lock was killed before it could remove it.
            rm -rf "$linux_lock"
            continue
        fi
        if [ -n "$owner" ] && [ "$owner" != "$said" ]; then
            echo "check: waiting for the Linux part of the check in ${owner#* } (process $pid)" >&2
            said=$owner
        fi
        sleep 5
    done
    trap 'rm -rf "$linux_lock"' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    echo "$$ $PWD" >"$linux_lock/owner"
}

linux() {
    if ! docker info >/dev/null 2>&1; then
        echo "check: Docker isn't running, so the Linux part can't run." >&2
        return 1
    fi
    lock_linux
    linux_locked
    status=$?
    rm -rf "$linux_lock"
    trap - EXIT INT TERM
    return "$status"
}

linux_locked() {
    docker image inspect ruta-linux >/dev/null 2>&1 || docker build -t ruta-linux linux || return 1
    # A name of its own, because linux/run.sh names the container ruta-linux by default, and
    # another session may be using that one. The container's coreutils have `timeout`.
    RUTA_CONTAINER="ruta-check-$$" linux/run.sh sh -c '
        cargo clippy --locked --all-targets -- -D warnings &&
            cargo test --locked --no-run &&
            timeout -k 10 "$0" cargo test --locked' "$((test_minutes * 60))"
    status=$?
    [ "$status" -eq 124 ] && hang Linux
    return "$status"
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
