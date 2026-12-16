# Ruta

Ruta is a desktop app that arranges terminals on a grid and shows the files and git changes of the focused terminal's folder. Simplicity comes first in every part of it.

- `docs/design.md` holds the settled design, one section per area. Before any work, read its opening and the section of each area you change, and "Look" for anything that draws. `grep -n '^## ' docs/design.md` lists the sections with their lines.
- `docs/rust-standards.md` holds the rules for the Rust code: a functional core, named styling values, no repeated code and the three commands that gate a change. Read it before writing or changing code.
- `GLOSSARY.md` defines the terms. Use them in code, comments and commits.
- `docs/adr/` records the decisions that are hard to reverse.
- `docs/facts.md` records behavior of GPUI, GPUI Kit, alacritty_terminal, the platforms and Claude Code that their docs don't state. Read its section before you work around a library.
- `docs/performance.md` holds the test, size and speed numbers of each release and says how to measure them.
