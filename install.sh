#!/bin/sh
# Installs the latest release of Ruta from GitHub. On macOS it puts Ruta.app in
# /Applications, or in ~/Applications when /Applications isn't writable. On Linux it puts
# the binary in ~/.local/bin and a desktop entry in ~/.local/share/applications.
#
#     curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh
#
# Running it again installs the latest release over the installed one.
# docs/adr/0004-releases-with-an-install-script.md has the reasons.
set -eu

releases=https://github.com/janlonden/ruta/releases/latest/download

say() {
    printf 'ruta: %s\n' "$1"
}

fail() {
    printf 'ruta: %s\n' "$1" >&2
    exit 1
}

# The archive of this machine's platform. On macOS the hardware decides, and not `uname -m`,
# which prints x86_64 in a shell under Rosetta on Apple Silicon. An Intel Mac lacks the key
# hw.optional.arm64, so sysctl fails there. The Linux archives stay gzip, because GNU tar
# unpacks xz with the program xz, which the base installs of Debian and Ubuntu lack.
archive_name() {
    case "$(uname -s)" in
    Darwin)
        if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
            echo ruta-macos-arm64.tar.xz
        else
            echo ruta-macos-x86_64.tar.xz
        fi
        ;;
    Linux)
        case "$(uname -m)" in
        x86_64) echo ruta-linux-x86_64.tar.gz ;;
        aarch64 | arm64) echo ruta-linux-aarch64.tar.gz ;;
        *) fail "releases exist only for x86_64 and aarch64 on Linux. https://github.com/janlonden/ruta/blob/main/docs/install.md says how to build Ruta from source." ;;
        esac
        ;;
    *)
        fail "releases exist only for macOS and Linux."
        ;;
    esac
}

# The checksum comes from the same release as the archive, so it catches a broken download
# and not a changed release.
download() {
    archive=$1
    folder=$2
    say "downloading $archive"
    curl -fsSL -o "$folder/$archive" "$releases/$archive"
    curl -fsSL -o "$folder/$archive.sha256" "$releases/$archive.sha256"
    # The script compares the hashes itself, because the `-c` check of macOS's sha256sum
    # passes a malformed checksum file with only a warning.
    expected=$(cut -d ' ' -f 1 <"$folder/$archive.sha256")
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$folder/$archive" | cut -d ' ' -f 1)
    else
        actual=$(shasum -a 256 "$folder/$archive" | cut -d ' ' -f 1)
    fi
    [ -n "$expected" ] && [ "$expected" = "$actual" ] ||
        fail "the checksum of $archive doesn't match. Nothing was installed."
    # The macOS archives are xz and the Linux ones gzip. bsdtar and GNU tar both tell the
    # compression from the file.
    tar -xf "$folder/$archive" -C "$folder"
}

install_macos() {
    folder=$1
    applications=/Applications
    [ -w "$applications" ] || applications=$HOME/Applications
    mkdir -p "$applications"
    # The new bundle moves next to the old one first, which may copy it across volumes and
    # can fail. Only then does the old one go, so a failed copy leaves the old one in place.
    rm -rf "$applications/.Ruta.app.new"
    mv "$folder/Ruta.app" "$applications/.Ruta.app.new"
    rm -rf "$applications/Ruta.app"
    mv "$applications/.Ruta.app.new" "$applications/Ruta.app"
    say "installed $applications/Ruta.app"
    say "a running Ruta keeps the old version until it quits"
}

install_linux() {
    folder=$1
    bin=${XDG_BIN_HOME:-$HOME/.local/bin}
    applications=${XDG_DATA_HOME:-$HOME/.local/share}/applications
    mkdir -p "$bin" "$applications"
    # Writing to a temporary name and renaming it replaces the binary of a running Ruta,
    # where a copy over it would fail with "text file busy".
    cp "$folder/ruta" "$bin/.ruta.new"
    chmod 755 "$bin/.ruta.new"
    mv "$bin/.ruta.new" "$bin/ruta"
    # Ruta reads no arguments, so the entry leaves out the TerminalEmulator category, through
    # which other programs would start it with `-e <command>`. The quotes keep a path with
    # spaces whole.
    cat >"$applications/ruta.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Ruta
Comment=Terminals on a grid, with the files and git changes of their folders
Exec="$bin/ruta"
Terminal=false
Categories=System;
EOF
    say "installed $bin/ruta and $applications/ruta.desktop"
    case ":$PATH:" in
    *":$bin:"*) ;;
    *) say "$bin is not on PATH, so the shell won't find ruta, but the app launcher will" ;;
    esac
}

# The whole script is a function that runs on the last line, so a download that stops
# halfway through runs nothing.
main() {
    archive=$(archive_name)
    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    download "$archive" "$folder"
    case "$archive" in
    ruta-macos-*) install_macos "$folder" ;;
    ruta-linux-*) install_linux "$folder" ;;
    *) fail "install.sh has no install step for $archive. Nothing was installed." ;;
    esac
}

main
