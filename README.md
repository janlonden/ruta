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
- **Sidebar.** The sidebar follows the folder of the focused terminal. A switch at its top shows the file tree, or the changes list with the added and removed lines of each file. It shows folders on this computer, not the folder of an SSH session or a container.
- **Preview.** A file or a diff from the sidebar opens in the preview, over the window or in a panel beside the grid. A button in the preview's header moves it from one place to the other, and the next preview opens where the last one was. Beside the grid it covers no terminal, and its left edge drags. A click with ⌘ or Ctrl on a file path in a terminal's text opens that file too, at the line when the path has one, such as `src/main.rs:42`. A diff shows side by side or unified.
- **Zoomed and minimized terminals.** A zoomed terminal covers the whole grid while the others keep running. A minimized terminal leaves the grid, its process keeps running, and the Shelf under the grid lists it.
- **Terminals that outlive a quit.** A quit, a closed last window and a crash leave the shells running, and the next launch shows each terminal again with its earlier output. A Claude Code session keeps working while Ruta is closed. "Restart Ruta" after an update keeps the terminals too, when the new Ruta can talk to the running shells. "End all terminals and quit" ends them. After a reboot, each terminal shows its saved text above a new shell, and a Claude Code session in it resumes.
- **Command palette.** `⇧⌘P` (`Ctrl+Shift+P` on Linux and Windows), or a click on the field in the middle of the toolbar, opens the command palette. Its scopes are All, Terminals, Commands, Files, In files and Settings, and Tab moves to the next one. Terminals lists the window's terminals, on the grid and on the Shelf. Commands lists the commands with their keys. Files finds a file by letters of its path, and In files finds the lines that hold a text and opens the preview at the line. All shows the matches of the other scopes, except In files. The config file changes the keys.
- **Keys on ⌘.** On macOS, holding ⌘ alone for 400 ms shows a bar of the main keys over the bottom of the window, read from the config file. The release of ⌘ hides it, and so does a key or a click, which acts as it does without the bar. "Show the keys" in the command palette shows the bar on every platform.
- **Themes and settings.** Ruta has eight built-in themes, one for light and one for dark at a time, and reads theme files of your own. The command palette's scope Settings changes the font, the themes, the shell and the editor with a switch, a choice or a number in each row, and writes them into the config file. A theme's row opens the themes in the palette, each with a swatch of its colors.

Ruta runs on macOS, Linux and Windows. `docs/config.md` describes the config file.

## Size

Ruta 0.7.2 for Apple Silicon is a 6.0 MB download, and its app takes 20.3 MB installed. The Intel app is a download of its own. The installed size is `du -sk` of the unpacked app. A MB is 1,024 KB of 1,024 bytes, the unit of `du -sk`. `docs/performance.md` has the size of every Ruta archive and how it was measured.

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
