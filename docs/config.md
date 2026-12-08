# Config

All settings live in `~/.config/ruta/config.toml`, in `$XDG_CONFIG_HOME/ruta/config.toml` when `XDG_CONFIG_HOME` is set and not empty, or in `%APPDATA%\ruta\config.toml` on Windows: the grid size, the keys, the font, the themes, the colors, the editor command, the shell, `shell-integration`, the `[env]` table, the cursor, `option-as-meta`, `check-for-updates`, `notify-after-seconds` and `scrollback`. Ruta reloads the file when it changes. The settings sheet, which "Settings" opens with `⌘,` (`Ctrl+Alt+,` on Linux, `Ctrl+,` on Windows), writes the keys it changes into the file and keeps your comments and the order of the keys. It covers the font family, the font size, `theme-mode`, `theme.light`, `theme.dark`, the shell, `shell-integration`, the editor, `option-as-meta`, `check-for-updates` and `notify-after-seconds`. "Open the config file" in the palette or the sheet opens the file in the editor.

`shell` is a program and its arguments, as in `shell = ["C:\\Program Files\\Git\\bin\\bash.exe", "-l"]`. Without it a terminal runs `$SHELL` with `-l` on macOS and Linux, and `pwsh` or else `powershell` on Windows. A change applies to the next new terminal. `editor` is the command that "Open in editor" runs. It may hold `{file}`, `{line}` and `{column}`. Ruta puts the path, quoted for the terminal's shell, in place of `{file}`. It puts the line and the column that the preview marks in place of the other two, or `1` when the preview marks none. A command without `{file}` gets the path appended. Examples:

```toml
editor = "vim +{line} {file}"              # vim
editor = "hx {file}:{line}:{column}"       # Helix
editor = "code -g {file}:{line}:{column}"  # VS Code
```

Another word in braces, such as `{path}`, is a problem of the config file. Without `editor` the shell runs `${EDITOR:-vi}` on macOS and Linux, which gives `vi` when `EDITOR` is unset or empty. On Windows Ruta runs `EDITOR`, or `edit` when `EDITOR` is unset or empty.

`notify-after-seconds` is the run time in whole seconds, from 0 to 86400, from which a command that ends in a terminal without the focus posts a notification and gets the ended mark on the grid. A minimized terminal gets the mark for every command that ends. It is 10 by default, and 0 turns off the notification and the mark on the grid. The settings sheet shows it too.

```toml
notify-after-seconds = 30
```

`shell-integration` is `true` by default. It makes zsh, bash and fish on macOS and Linux, and PowerShell on Windows, tell Ruta the exit status of each command, which colors the ended mark. PowerShell and cmd on Windows tell Ruta the shell's folder too. cmd tells no exit status. On macOS and Linux Ruta starts the shell so that it reads a startup file of Ruta's, which reads your own startup files as the shell would. On Windows PowerShell runs a script of Ruta's after your profile, which wraps your prompt. `false` starts each new terminal without it, and a terminal's folder on Windows is then the folder its shell started in. A change applies to the next new terminal. The settings sheet shows it too.

```toml
shell-integration = false
```

`scrollback` is the number of lines of scrollback that a terminal keeps, from 0 to 100,000. The default is 10,000. A change applies to the next new terminal, and a running terminal keeps its size.

```toml
scrollback = 50000
```

## Cursor

`cursor.shape` is `"block"`, `"bar"` or `"underline"`, and `cursor.blink` is `true` or `false`. The cursor is a steady block by default:

```toml
[cursor]
shape = "bar"
blink = true
```

A change applies at once to every terminal. A program that sets its own cursor, as Neovim does in insert mode, keeps it until the program resets it. A blinking cursor shows for 530 milliseconds and hides for 530, and starts over at each key. Only the terminal with the keyboard blinks.

## Font

`font.ligatures` turns the font's ligatures on or off, and is `true` by default. It covers all text in the font: the terminals, the sidebar, the palette and the preview. With `false`, Ruta turns off the font features `liga` and `calt`, so `->` draws as two characters in Fira Code or JetBrains Mono. A font without ligatures looks the same either way.

```toml
[font]
family = "JetBrains Mono"
ligatures = false
```

## Themes

`theme.light` and `theme.dark` name the theme for each appearance. Both are `"Ruta"`, Ruta's own colors, by default:

```toml
[theme]
light = "Solarized"
dark = "Tokyo Night"
```

`theme-mode` decides which appearance shows. `"system"`, the default, follows the system's light or dark, and `"light"` or `"dark"` forces one in every window:

```toml
theme-mode = "dark"
```

"Switch light and dark" in the command palette writes `theme-mode` with the opposite of the appearance that shows, and "Follow the system's appearance" writes `"system"`. Ruta changes only that line of the file.

"Choose theme" in the command palette, or the rows "Theme for light" and "Theme for dark" of the settings sheet, list the themes. The window shows each theme as it is selected, Enter writes `theme.light` and `theme.dark`, and Esc writes nothing. Tab switches between the list for light and the list for dark. It is the command `palette-other-appearance` in the `[keys]` table.

The built-in themes are Ruta, Catppuccin, Dracula, Gruvbox, Nord, Rosé Pine, Solarized and Tokyo Night. Nord has a theme for dark only. A name that is no theme for its appearance is a problem of the config file, and the problem lists the names that are.

The `[colors]` table sets colors on top of the theme in use. Its tables `[colors.light]` and `[colors.dark]` take these keys: `window-background`, `unfocused-terminal-background`, `terminal-background`, `box-background`, `foreground`, `dim`, `accent`, `cursor`, and `ansi`, a list of the 16 colors from black to bright white. A color is written as `"#rrggbb"`.

```toml
[colors.dark]
accent = "#ff9e64"
```

A theme file of your own goes in the folder `themes` next to the config file, such as `~/.config/ruta/themes/paper.toml`. Its name without `.toml` is the theme's name. It holds the keys of the `[colors]` table, in a `[light]` table, a `[dark]` table or both:

```toml
[light]
window-background = "#ebe7df"
terminal-background = "#fbf9f4"
foreground = "#2b2a27"
accent = "#b4532a"
```

A color that the file leaves out is the color of Ruta's own theme. A theme file wins over a built-in theme of the same name and appearance. A problem in a theme file, such as a bad color, is a problem of the config file. Ruta reloads the theme files when one changes, as it reloads the config file. The files in `src/themes/` of Ruta's repository are the built-in themes, in the same form.

## Environment

The `[env]` table sets environment variables for every new shell. Each value is a string:

```toml
[env]
EDITOR = "hx"
LANG = "sv_SE.UTF-8"
```

The table wins over the variables that Ruta sets itself, such as `TERM=xterm-256color` and `TERM_PROGRAM=ruta`, and a `PATH` in it replaces the `PATH` that Ruta gives its shells. On Windows cmd's shell integration keeps working with a `PROMPT` from the table, and on macOS and Linux the integration of zsh, bash and fish keeps working with a `ZDOTDIR`, `XDG_DATA_DIRS`, `ENV` or `HISTFILE` from the table. A change applies to the next new terminal, and the running shells keep their environment. A value that isn't a string, an empty name and a name with `=` in it are problems of the config file.
