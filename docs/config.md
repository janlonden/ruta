# Config

All settings live in `~/.config/ruta/config.toml`, in `$XDG_CONFIG_HOME/ruta/config.toml` when `XDG_CONFIG_HOME` is set and not empty, or in `%APPDATA%\ruta\config.toml` on Windows: the grid size, the keys, the font, the colors, the editor command, the shell, `option-as-meta` and `check-for-updates`. Ruta reloads the file when it changes and never writes it.

`shell` is a program and its arguments, as in `shell = ["C:\\Program Files\\Git\\bin\\bash.exe", "-l"]`. Without it a terminal runs `$SHELL` with `-l` on macOS and Linux, and `pwsh` or else `powershell` on Windows. A change applies to the next new terminal. `editor` is the command that "Open in editor" runs. It may hold `{file}`, `{line}` and `{column}`. Ruta puts the path, quoted for the terminal's shell, in place of `{file}`. It puts the line and the column that the preview marks in place of the other two, or `1` when the preview marks none. A command without `{file}` gets the path appended. Examples:

```toml
editor = "vim +{line} {file}"              # vim
editor = "hx {file}:{line}:{column}"       # Helix
editor = "code -g {file}:{line}:{column}"  # VS Code
```

Another word in braces, such as `{path}`, is a problem of the config file. Without `editor` the shell runs `${EDITOR:-vi}` on macOS and Linux, which gives `vi` when `EDITOR` is unset or empty. On Windows Ruta runs `EDITOR`, or `edit` when `EDITOR` is unset or empty.
