# Ruta writes the config file

Until now Ruta only read `config.toml`. `docs/design.md` said "the app never writes the file" in "Config" and "Look", and the font size commands keep their change in the state file for that reason. A new user met Ruta through a TOML file and a command palette, with no window to change a setting. Jan decided on 2026-12-07 that a settings sheet, "Choose theme", "Switch light and dark" and "Follow the system's appearance" write the keys they change into `config.toml`. `.scratch/setup/` in the checkout has the spec and the tickets.

`config::edit::set` takes the file's text, a dotted key such as `font.size` and a value, and returns the new text. It parses the text with `toml_edit`, which keeps the comments, the blank lines and the order of the keys, and it changes only the key's line, or adds the key at the end of its table, or adds the table at the end of the file. `settings::write` runs the read, the change and the write off the main thread, one write after the other. The watch of the config folder reloads the file, so a write applies as an edit by hand does.

## Trade-offs

- **A sheet that writes the file, against a file only the user edits.** A new user doesn't have to learn TOML to change the font. The file stays the one place that holds the settings, so a setting the sheet changes is in the file the user reads and can put in a folder of dotfiles.
- **`toml_edit`, against a writer of Ruta's own.** `toml_edit` keeps the user's comments and the order of the keys, so a file edited by hand and by the sheet stays readable. It was already in `Cargo.lock` as 0.25 through another crate, so the build gains no crate. It is a new direct dependency.

## Considered options

- **(a) No window, and a commented template that "Open the config file" writes when no file exists.** The user still learns the keys from the file, and the palette stays the only way in.
- **(b) A settings sheet that writes the file through `toml_edit`.** The choice.

## Consequences

- A key set to its default stays in the file with the default, so the user sees what changed.
- A write in place keeps a link to the file. A missing file and its folder are made.
- A file that isn't valid TOML, a key under a value that isn't a table, and a write that fails change nothing. The problems box says why under the config file's heading, until a write succeeds or the file is read again.
