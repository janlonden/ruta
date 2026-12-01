# Ruta

Ruta is a desktop app that arranges terminals on a grid and shows the files and git changes of the focused terminal's folder. Each terminal covers a rectangle of whole cells on the grid, and terminals never overlap. A sidebar lists the files and the git changes of the focused terminal's folder, and a preview shows a file or its diff. Ruta runs on macOS and Linux.

Ruta is at version 0.0.0. It has no releases, installer or code signing, so you build it from source.

## Build and run

Ruta needs a Rust toolchain that supports the 2024 edition.

    cargo run --release

On macOS, a bare binary can't post notifications. `macos/bundle.sh` builds `Ruta.app` with the app icon, and `macos/README.md` explains it:

    macos/bundle.sh
    open target/release/Ruta.app

On Linux, the build needs the development packages of fontconfig, freetype, Vulkan, Wayland, X11, xcb and xkbcommon. `linux/Dockerfile` lists them for Debian. `linux/README.md` builds, tests and runs Ruta in a container under X11 and Wayland.

## Config

All settings live in `~/.config/ruta/config.toml`: the grid size, the keys, the font, the colors, the editor command and `option-as-meta`. Ruta reloads the file when it changes and never writes it.

## Docs

- `docs/design.md` holds the design.
- `GLOSSARY.md` defines the terms.
- `docs/adr/` records the decisions that are hard to reverse.
- `docs/rust-standards.md` holds the rules for the code and the three commands that gate a change.

## License

Ruta is licensed under either the MIT license (`LICENSE-MIT`) or the Apache License 2.0 (`LICENSE-APACHE`), at your option.
