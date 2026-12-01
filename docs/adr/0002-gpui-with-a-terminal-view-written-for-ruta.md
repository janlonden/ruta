# GPUI through a pinned snapshot, with a terminal view written for Ruta

Ruta is built on GPUI and GPUI Kit, with `alacritty_terminal` for terminal emulation and a terminal view that we write ourselves. Jan decided this on 2026-11-30. It is the only candidate that is all Rust and already has a tree, a read-only editor with highlighting, a diff view and a command palette.

Two parts of this would surprise a reader:

- **GPUI comes from `gpui-pre`, not from `gpui`.** The official `gpui` crate on crates.io was 0.2.2 from 2025-10-22, 13 months old on the day of the decision. `gpui-pre` is a weekly snapshot of Zed's GPUI that the GPUI Kit maintainer publishes. Ruta pins the exact `gpui-pre` version that its GPUI Kit version pins, because GPUI's README warns of breaking changes before 1.0.
- **Ruta has its own terminal view.** Zed's `terminal` and `terminal_view` crates are GPL-3.0-or-later and depend on 17 crates inside Zed. The community crates `gpui-terminal` and `gpui_xterm` lacked selection, scrollback navigation or documented input-method support. So Ruta paints the cells, encodes keys and mouse input, and handles selection and scrolling itself, on the terminal state that `alacritty_terminal` keeps.

## Considered options

- **Tauri 2 with xterm.js.** It needs the least terminal code. The interface would be TypeScript in a webview, and Tauri's Linux graphics page documents high input latency for terminals on WebKitGTK. It is the fallback if the GPUI spike fails.
- **iced with `iced_term`.** The terminal widget is maintained, but the tree, the diff view and the palette would be ours to build, and iced calls itself experimental.
- **egui with `egui_term`.** The terminal widget had one release, in 2025.
- **libghostty-vt for emulation.** Its C interface became stable at 1.0 in November 2026, but the Rust crate predated 1.0 and needs Zig to build.

## Consequences

- A GPUI Kit upgrade and a `gpui-pre` upgrade happen together, as one change.
- The terminal view is the largest single piece of work. A spike proves it before other work starts.
- Git status and diffs come from the `git` binary, and file watching from `notify`.
