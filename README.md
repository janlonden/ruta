<p align="center"><img src="site/logo.svg" width="96" height="96" alt="The Ruta logo"></p>

<h1 align="center">Ruta, a terminal grid for coding agents</h1>

<p align="center">Ruta is a desktop app for running several coding agents side by side. It marks the terminal whose agent waits for you, shows the git changes in the focused terminal's folder, and keeps the agents running when you quit.</p>

<p align="center"><a href="https://janlonden.github.io/ruta/">Website</a> · <a href="https://github.com/janlonden/ruta/releases">Releases</a></p>

## Install

macOS 12 or newer, and Linux on x86_64 or aarch64 with glibc 2.35 or newer:

    curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh

The macOS app runs on Apple Silicon and Intel. Jan builds the Intel app and doesn't test it.

Windows 11, in PowerShell:

    irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex

`docs/install.md` says where the scripts put Ruta, how Ruta updates itself, how to uninstall it and how to build it from source.

<p align="center"><img src="https://janlonden.github.io/ruta/images/ruta.gif" width="960" alt="Two terminals on the grid run Claude Code. The first to finish gets the yellow attention mark, its diff opens from the changes list, and a drag of a title swaps two terminals."></p>

## Features

- **Grid.** Each terminal covers a rectangle of whole cells on the grid, and terminals never overlap. Drag a title onto another terminal to swap the two, and drag an edge to resize.
- **Attention mark.** A terminal whose program rings the bell or sends a notification gets a yellow dot on its title, and a notification when the window isn't active. "Turn on Claude Code's notifications in Ruta" adds a hook to Claude Code's settings, so the dot shows which session waits for you.
- **Ended mark.** A command that ran at least 10 seconds and ends in a terminal you aren't looking at gives that terminal a green check, or a red cross when the command failed, and posts a notification. `notify-after-seconds` in the config file sets the 10 seconds.
- **Sidebar.** The sidebar follows the folder of the focused terminal. It shows the file tree, or the changes list with the added and removed lines of each file. It shows folders on this computer, not the folder of an SSH session or a container.
- **Preview.** A file or a diff from the sidebar opens in the preview, a sheet over the grid. A click with ⌘ or Ctrl on a file path in a terminal's text opens that file too, at the line when the path has one, such as `src/main.rs:42`. A diff shows side by side or unified.
- **Zoomed and minimized terminals.** A zoomed terminal covers the whole grid while the others keep running. A minimized terminal leaves the grid, its process keeps running, and the minimized bar lists it.
- **Terminals that outlive a quit.** A quit, a closed last window and a crash leave the shells running, and the next launch shows each terminal again with its earlier output. A Claude Code session keeps working while Ruta is closed. "Restart Ruta" after an update keeps the terminals too, when the new Ruta can talk to the running shells. "End all terminals and quit" ends them. After a reboot, each terminal shows its saved text above a new shell, and a Claude Code session in it resumes.
- **Search and command palette.** The file search finds a file by letters of its path. Search in files finds the lines that hold a text and opens the preview at the line. The command palette lists every command with its key, and the config file changes the keys.
- **Themes and settings.** Ruta has eight built-in themes, one for light and one for dark at a time, and reads theme files of your own. The settings sheet changes the font, the themes, the shell and the editor, and writes them into the config file.

Ruta runs on macOS, Linux and Windows. `docs/config.md` describes the config file.

## Size

Ruta 0.7.0 for Apple Silicon is a 6.5 MB download, and its app takes 21.8 MB installed. The Intel app is a download of its own. The other terminals' official macOS downloads each hold one app for both Apple Silicon and Intel.

| App | Version | Download | Installed app |
| --- | --- | --- | --- |
| Alacritty | 0.17.0 | 5.9 MB dmg | 14 MB |
| **Ruta, Apple Silicon** | **0.7.0** | **6.5 MB tar.xz** | **21.8 MB** |
| Ghostty | 1.4.0 | 32.5 MB dmg | 67 MB |
| iTerm2 | 3.7.9 | 74.5 MB zip | 275 MB |
| Kitty | 0.51.1 | 77.2 MB dmg | 247 MB |
| WezTerm | 20240203-110809-5046fc22 | 98.2 MB zip | 254 MB |
| Warp | 0.2026.12.02.08.21.stable_02 | 327.5 MB dmg | 882 MB |

The installed size is `du -sk` of the unpacked app. A MB is 1,024 KB of 1,024 bytes, the unit of `du -sk`. The other terminals' sizes are of their latest releases on 2026-12-10. `docs/performance.md` has the size of every Ruta archive and how it was measured.

## Docs

- `docs/install.md` covers install, update, uninstall and building from source.
- `docs/config.md` describes the config file.
- `docs/design.md` holds the design.
- `GLOSSARY.md` defines the terms.
- `docs/adr/` records the decisions that are hard to reverse.
- `docs/rust-standards.md` holds the rules for the code and the three commands that gate a change.
- `docs/releasing.md` says how to publish a release and the site.
- `docs/performance.md` holds Ruta's measured test times, sizes and speed, one row per release.

## License

Ruta is licensed under either the MIT license (`LICENSE-MIT`) or the Apache License 2.0 (`LICENSE-APACHE`), at your option.
