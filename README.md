<img src="macos/icon.svg" width="96" height="96" alt="The Ruta app icon">

# Ruta

Ruta is a desktop app that arranges terminals on a grid and shows the files and git changes of the focused terminal's folder. Each terminal covers a rectangle of whole cells on the grid, and terminals never overlap. A sidebar lists the files and the git changes of the focused terminal's folder, and a preview shows a file or its diff. Ruta runs on macOS, Linux and Windows.

## Install

On an Apple Silicon Mac, or on x86_64 Linux with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later):

    curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh

On macOS the script puts `Ruta.app` in `/Applications`, or in `~/Applications` when your account can't write to `/Applications`. On Linux it puts the binary in `~/.local/bin` and the launcher entry in `~/.local/share/applications`, or in `$XDG_BIN_HOME` and `$XDG_DATA_HOME/applications` when those are set. Linux needs a Vulkan driver, which desktop distributions install by default.

The app has an ad-hoc signature and Apple hasn't notarized it. The script downloads it with curl, which doesn't mark the file as downloaded, so macOS opens it without a warning. `docs/adr/0004-releases-with-an-install-script.md` has the reasons for this setup.

Running the command again updates Ruta to the latest release. Ruta doesn't update itself.

To uninstall, delete the app and, if you want, its config and saved windows. The commands below use the default folders:

    # macOS
    rm -rf /Applications/Ruta.app ~/.config/ruta ~/Library/Application\ Support/ruta

    # Linux
    rm -rf ~/.local/bin/ruta ~/.local/share/applications/ruta.desktop ~/.config/ruta ~/.local/state/ruta

## Build from source

Other machines build Ruta from source. It needs a Rust toolchain that supports the 2024 edition.

    cargo run --release

On macOS, a bare binary can't post notifications. `macos/bundle.sh` builds `Ruta.app` with the app icon, and `macos/README.md` explains it:

    macos/bundle.sh
    open target/release/Ruta.app

On Linux, the build needs the development packages of fontconfig, freetype, Vulkan, Wayland, X11, xcb and xkbcommon. `linux/Dockerfile` lists them for Debian. `linux/README.md` builds, tests and runs Ruta in a container under X11 and Wayland.

Windows has no prebuilt release yet, so Windows 11 builds Ruta from source. The build needs Rust's `x86_64-pc-windows-msvc` toolchain, which `rustup` installs by default, and the Visual Studio Build Tools with the "Desktop development with C++" workload. That workload brings the MSVC linker and the Windows SDK. The SDK has `rc.exe`, which embeds GPUI's manifest in the binary, and `fxc.exe`, which a release build uses for the shaders. The sidebar runs `git`, so Git for Windows must be on PATH. Run the build in PowerShell:

    cargo run --release

A terminal runs PowerShell 7 (`pwsh.exe`) when it is on PATH, and Windows PowerShell otherwise.

## Config

All settings live in `~/.config/ruta/config.toml`, or in `%APPDATA%\ruta\config.toml` on Windows: the grid size, the keys, the font, the colors, the editor command, the shell and `option-as-meta`. Ruta reloads the file when it changes and never writes it.

`shell` is a program and its arguments, as in `shell = ["C:\\Program Files\\Git\\bin\\bash.exe", "-l"]`. Without it a terminal runs `$SHELL` with `-l` on macOS and Linux, and `pwsh` or else `powershell` on Windows. A change applies to the next new terminal. `editor` is the command that "Open in editor" runs. Without it the shell runs `${EDITOR:-vi}` on macOS and Linux, and on Windows Ruta runs `EDITOR`, or `edit` when `EDITOR` is unset.

## Docs

- `docs/design.md` holds the design.
- `GLOSSARY.md` defines the terms.
- `docs/adr/` records the decisions that are hard to reverse.
- `docs/rust-standards.md` holds the rules for the code and the three commands that gate a change.
- `docs/releasing.md` says how to publish a release.

## License

Ruta is licensed under either the MIT license (`LICENSE-MIT`) or the Apache License 2.0 (`LICENSE-APACHE`), at your option.
