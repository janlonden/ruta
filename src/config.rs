//! The settings from the config file, checked. `config::path` says where the file lives. This
//! module is in the pure core, and `config/file.rs` in the edge reads the file. A missing or
//! empty file gives the defaults, and a setting that is left out keeps its default.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::colors::Theme;
use crate::command::{Command, Platform};
use crate::cursor::{self, Cursor};
use crate::editor;
use crate::font_size;
use crate::grid::{Direction, GridSize};
use crate::keys::OptionKey;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;
use crate::themes::{self, Appearance, ColorsTable, ThemeFile, ThemeMode};

pub(crate) mod edit;
mod file;

#[cfg(windows)]
pub(crate) use file::is_program;
pub use file::path;
pub(crate) use file::{load, make_folder, write};

/// The key that forces light or dark, which "Switch light and dark" writes.
pub(crate) const THEME_MODE: &str = "theme-mode";
/// The keys of the settings that the settings sheet shows, as the file writes them. The keys
/// of the themes are `Appearance::theme_key`.
pub(crate) const FONT_FAMILY: &str = "font.family";
pub(crate) const FONT_SIZE: &str = "font.size";
pub(crate) const SHELL: &str = "shell";
pub(crate) const SHELL_INTEGRATION: &str = "shell-integration";
pub(crate) const OPTION_AS_META: &str = "option-as-meta";
pub(crate) const EDITOR: &str = "editor";
pub(crate) const CHECK_FOR_UPDATES: &str = "check-for-updates";
pub(crate) const NOTIFY_AFTER_SECONDS: &str = "notify-after-seconds";
/// The run time from which a command that ends in a terminal without the focus notifies,
/// when the config file sets none.
pub(crate) const NOTIFY_AFTER: Duration = Duration::from_secs(10);
/// The most seconds that `notify-after-seconds` takes, one day.
pub(crate) const NOTIFY_AFTER_MAX_SECONDS: u64 = 86_400;
/// The key of the lines of scrollback that a new terminal keeps.
const SCROLLBACK: &str = "scrollback";
/// The lines of scrollback when the config file sets none, alacritty's default
/// (`docs/design.md`, Terminal features).
pub(crate) const SCROLLBACK_LINES: usize = 10_000;
/// The lines of scrollback that the config file may set.
const SCROLLBACK_RANGE: RangeInclusive<usize> = 0..=100_000;
const CURSOR_SHAPE: &str = "cursor.shape";
const CURSOR_BLINK: &str = "cursor.blink";
/// The table that binds keys to commands.
const KEYS: &str = "keys";
/// The table of the variables that every new shell gets.
const ENV: &str = "env";
/// The name of the folder of the user's theme files, next to the config file.
pub(crate) const THEMES_FOLDER: &str = "themes";
/// The columns of the grid when the config file sets none.
pub(crate) const COLUMNS: u16 = 24;
/// The rows of the grid when the config file sets none.
pub(crate) const ROWS: u16 = 12;
/// The grid when the config file sets none.
const GRID: GridSize = GridSize::new(COLUMNS, ROWS).expect("24 by 12 cells is a grid size");
// The name under which GPUI loads SF Mono, the monospace font of macOS. The system lists no
// family called "SF Mono".
const FONT_FAMILY_MACOS: &str = ".AppleSystemUIFontMonospaced";
/// The name of SF Mono that the docs and the settings sheet write.
const SF_MONO: &str = "SF Mono";
// GPUI on Linux matches a family by its exact name and falls back to a proportional font,
// so the default is a monospace font that nearly every distribution installs.
const FONT_FAMILY_LINUX: &str = "DejaVu Sans Mono";
// Windows 11 has Cascadia Mono through Windows Terminal. GPUI on Windows also falls back to a
// proportional font, so a system without it gets Consolas, which every Windows has.
const FONT_FAMILY_WINDOWS: &str = "Cascadia Mono";
const FONT_FAMILY_WINDOWS_FALLBACK: &str = "Consolas";
/// The problem with a `shell` that names no program.
const SHELL_WITHOUT_PROGRAM: &str =
    r#"shell must start with a program, as in shell = ["/bin/zsh", "-l"]"#;
/// What `shell` must be when its value has another type.
const SHELL_WORDS: &str = r#"a list of words, as in shell = ["/bin/zsh", "-l"]"#;

/// The name of `family` as the docs and the settings sheet write it. GPUI loads SF Mono under
/// a name of its own.
pub(crate) fn font_family_name(family: &str) -> &str {
    if family == FONT_FAMILY_MACOS {
        SF_MONO
    } else {
        family
    }
}

/// The family that GPUI loads for `family` as the config file writes it. On macOS "SF Mono" is
/// the system's monospace font, which GPUI loads under a name of its own.
fn font_family(family: String, platform: Platform) -> Arc<str> {
    match platform {
        Platform::MacOs if family == SF_MONO => FONT_FAMILY_MACOS.into(),
        Platform::MacOs | Platform::Linux | Platform::Windows => family.into(),
    }
}

/// Whether `installed`, the font families of the system, has `family`. GPUI draws a family
/// that isn't installed with a proportional font.
pub(crate) fn is_installed(family: &str, installed: &[String]) -> bool {
    installed.iter().any(|name| name == family)
}

/// The settings of the app, checked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Config {
    /// The columns and rows of the grid.
    pub(crate) grid: GridSize,
    /// The one monospace font. The window and each terminal read it on every frame, and the
    /// `Arc` lets them take it without a copy.
    pub(crate) font_family: Arc<str>,
    /// The families that draw a character the font lacks, in order, before the platform's own
    /// fallback. GPUI takes the list in an `Arc`, so each frame shares it.
    pub(crate) font_fallbacks: Arc<Vec<String>>,
    /// `font.size`, in pixels, before the change that the font size commands make.
    pub(crate) font_size: f32,
    /// Whether the font draws its ligatures, from `font.ligatures` (`docs/design.md`, Look).
    pub(crate) ligatures: bool,
    /// The colors in light mode.
    pub(crate) light: Theme,
    /// The colors in dark mode.
    pub(crate) dark: Theme,
    /// The name of the theme for light, from `theme.light`.
    light_name: String,
    /// The name of the theme for dark, from `theme.dark`.
    dark_name: String,
    /// The user's theme files and the `[colors]` table, which "Choose theme" needs to list
    /// the themes and to show one (`docs/design.md`, Choose theme).
    user_themes: Vec<ThemeFile>,
    colors: ColorsTable,
    /// Whether the system's appearance shows, or light or dark is forced, from `theme-mode`.
    pub(crate) theme_mode: ThemeMode,
    /// The command that opens a file. `None` means the platform's default, which
    /// `editor::default_editor` gives.
    pub(crate) editor: Option<String>,
    /// What Option and a character key send on macOS, from `option-as-meta`.
    pub(crate) option_key: OptionKey,
    /// The program that a new terminal runs, with its arguments. `None` means the login
    /// shell, which `Shell::login` finds.
    pub(crate) shell: Option<Shell>,
    /// Whether a new terminal's shell starts with shell integration, from `shell-integration`
    /// (`docs/design.md`, Terminal features).
    pub(crate) shell_integration: ShellIntegration,
    /// Whether an Installed Ruta looks for an Update, from `check-for-updates`
    /// (`docs/design.md`, Updates).
    pub(crate) check_for_updates: bool,
    /// The run time from which a command that ends in a terminal without the focus gets the
    /// ended mark on the grid and a notification, from `notify-after-seconds`. Zero turns
    /// both off (`docs/design.md`, Notifications).
    pub(crate) notify_after: Duration,
    /// The lines of scrollback that a new terminal keeps, from `scrollback`. A running
    /// terminal keeps the size it started with (`docs/design.md`, Terminal features).
    pub(crate) scrollback: usize,
    /// The cursor of a terminal whose program sets none, from `cursor.shape` and
    /// `cursor.blink`.
    pub(crate) cursor: Cursor,
    /// The variables that every new shell gets on top of Ruta's own, from the `[env]` table
    /// (`docs/design.md`, Terminal features).
    pub(crate) env: BTreeMap<String, String>,
    /// The commands that have a key, and the key as the file writes it.
    keys: BTreeMap<Command, String>,
    /// The file's TOML, which says which keys the file sets. The settings sheet draws those in
    /// the text color (`docs/design.md`, Settings sheet).
    file: toml::Table,
}

/// One thing wrong with the config file, or with a theme file of the user next to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    /// The dotted key that the problem is about, such as `font.size`, with the index of an item
    /// of a list, as in `colors.dark.ansi[3]`. It is the table, such as `keys`, when two keys
    /// of the table clash or the name of a key in it is wrong. `None` when the problem is about
    /// no key: text that isn't TOML or doesn't have the file's shape, a file that can't be
    /// read, and anything in a theme file.
    pub(crate) key: Option<String>,
    /// The line that the window shows.
    pub(crate) text: String,
}

impl Problem {
    /// The problem `text` about `key`.
    pub(crate) fn of_key(key: impl Into<String>, text: impl Into<String>) -> Problem {
        Problem {
            key: Some(key.into()),
            text: text.into(),
        }
    }

    /// The problem `text` about no key of the config file.
    pub(crate) fn of_file(text: impl Into<String>) -> Problem {
        Problem {
            key: None,
            text: text.into(),
        }
    }
}

/// Everything wrong with a config file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConfigError {
    pub(crate) problems: Vec<Problem>,
}

impl ConfigError {
    /// The line of each problem, as the window shows it.
    #[cfg(test)]
    pub(crate) fn lines(self) -> Vec<String> {
        self.problems
            .into_iter()
            .map(|problem| problem.text)
            .collect()
    }
}

impl Config {
    /// The settings of a missing or empty file, with the default keys of `platform`.
    pub(crate) fn defaults(platform: Platform) -> Config {
        Config {
            grid: GRID,
            font_family: match platform {
                Platform::MacOs => FONT_FAMILY_MACOS,
                Platform::Linux => FONT_FAMILY_LINUX,
                Platform::Windows => FONT_FAMILY_WINDOWS,
            }
            .into(),
            font_fallbacks: Arc::default(),
            font_size: font_size::DEFAULT,
            ligatures: true,
            light: Theme::light(),
            dark: Theme::dark(),
            light_name: themes::RUTA.into(),
            dark_name: themes::RUTA.into(),
            user_themes: Vec::new(),
            colors: ColorsTable::default(),
            theme_mode: ThemeMode::System,
            editor: None,
            option_key: OptionKey::Character,
            shell: None,
            shell_integration: ShellIntegration::On,
            check_for_updates: true,
            notify_after: NOTIFY_AFTER,
            scrollback: SCROLLBACK_LINES,
            cursor: Cursor::default(),
            env: BTreeMap::new(),
            keys: Command::ALL
                .into_iter()
                .map(|command| (command, command.default_keys(platform).to_string()))
                .filter(|(_, keys)| !keys.is_empty())
                .collect(),
            file: toml::Table::new(),
        }
    }

    /// The config with Consolas in place of Cascadia Mono when `installed`, the font families
    /// of the system, lacks Cascadia Mono.
    #[must_use]
    pub(crate) fn with_installed_font(self, installed: &[String]) -> Config {
        if &*self.font_family != FONT_FAMILY_WINDOWS || is_installed(FONT_FAMILY_WINDOWS, installed)
        {
            return self;
        }
        Config {
            font_family: FONT_FAMILY_WINDOWS_FALLBACK.into(),
            ..self
        }
    }

    /// The config in `text` without theme files of the user.
    ///
    /// # Errors
    ///
    /// Returns the problems that `parse_with_themes` finds.
    #[cfg(test)]
    pub(crate) fn parse(text: &str, platform: Platform) -> Result<Config, ConfigError> {
        Config::parse_with_themes(text, &BTreeMap::new(), platform)
    }

    /// The config in `text`, with the defaults for `platform` where the text sets nothing.
    /// `theme_files` holds the text of each theme file of the user by its name.
    ///
    /// # Errors
    ///
    /// Returns every problem in the text and in the theme files: TOML that doesn't parse,
    /// values or keys that the app refuses, and a theme that doesn't exist.
    pub(crate) fn parse_with_themes(
        text: &str,
        theme_files: &BTreeMap<String, String>,
        platform: Platform,
    ) -> Result<Config, ConfigError> {
        let refused = |error: toml::de::Error| ConfigError {
            problems: vec![Problem::of_file(toml_problem(text, &error))],
        };
        // `File` comes from the text and not from the table, because only the text gives a
        // problem its line.
        let file: File = toml::from_str(text).map_err(refused)?;
        let mut config = Config {
            file: toml::from_str(text).map_err(refused)?,
            ..Config::defaults(platform)
        };
        let (user_themes, mut problems) = theme_files.iter().fold(
            (Vec::new(), Vec::new()),
            |(mut themes, mut problems), (name, text)| {
                match ThemeFile::parse(name, text) {
                    Ok(theme) => themes.push(theme),
                    Err(found) => problems.extend(found),
                }
                (themes, problems)
            },
        );

        let grid = file.grid.unwrap_or_default();
        if let Some(columns) = grid.columns {
            match u16::try_from(columns)
                .ok()
                .and_then(|length| config.grid.with_columns(length))
            {
                Some(size) => config.grid = size,
                None => problems.push(range_problem("grid.columns", columns, GridSize::COLUMNS)),
            }
        }
        if let Some(rows) = grid.rows {
            match u16::try_from(rows)
                .ok()
                .and_then(|length| config.grid.with_rows(length))
            {
                Some(size) => config.grid = size,
                None => problems.push(range_problem("grid.rows", rows, GridSize::ROWS)),
            }
        }

        let font = file.font.unwrap_or_default();
        let (family, mut problems) = string(FONT_FAMILY, font.family, problems);
        if let Some(family) = family {
            if family.trim().is_empty() {
                problems.push(Problem::of_key(
                    FONT_FAMILY,
                    format!("{FONT_FAMILY} must not be empty"),
                ));
            }
            config.font_family = font_family(family, platform);
        }
        if let Some(fallbacks) = font.fallbacks {
            config.font_fallbacks = Arc::new(fallbacks);
        }
        if let Some(ligatures) = font.ligatures {
            config.ligatures = ligatures;
        }
        if let Some(value) = font.size {
            match number(&value) {
                Some(size) => {
                    let (min, max) = (font_size::MIN, font_size::MAX);
                    if !(f64::from(min)..=f64::from(max)).contains(&size) {
                        problems.push(Problem::of_key(
                            FONT_SIZE,
                            format!("{FONT_SIZE} must be from {min} to {max}, not {size}"),
                        ));
                    }
                    config.font_size = size as f32;
                }
                None => problems.push(Problem::of_key(
                    FONT_SIZE,
                    format!("{FONT_SIZE} must be a number, not {}", as_written(&value)),
                )),
            }
        }

        let theme = file.theme.unwrap_or_default();
        let (light_name, problems) = string(Appearance::Light.theme_key(), theme.light, problems);
        let (dark_name, mut problems) = string(Appearance::Dark.theme_key(), theme.dark, problems);
        let mut named = |name: &Option<String>, appearance| {
            let name = name.as_deref()?;
            let found = themes::find(name, appearance, &user_themes);
            if found.is_none() {
                problems.push(theme_problem(name, appearance, &user_themes));
            }
            found
        };
        let (light, dark) = (
            named(&light_name, Appearance::Light),
            named(&dark_name, Appearance::Dark),
        );
        config.light = light.unwrap_or(config.light);
        config.dark = dark.unwrap_or(config.dark);
        config.light_name = light_name.unwrap_or(config.light_name);
        config.dark_name = dark_name.unwrap_or(config.dark_name);
        if let Some(value) = file.theme_mode {
            match value.as_str().and_then(ThemeMode::from_name) {
                Some(mode) => config.theme_mode = mode,
                None => problems.push(Problem::of_key(
                    THEME_MODE,
                    format!(
                        "{THEME_MODE} must be {}, not {}",
                        spoken_list(&ThemeMode::ALL.map(ThemeMode::name), "or"),
                        as_written(&value)
                    ),
                )),
            }
        }

        let colors = file.colors.unwrap_or_default();
        let (light, dark, found) = colors.clone().apply("colors.", &config.light, &config.dark);
        config.light = light.unwrap_or(config.light);
        config.dark = dark.unwrap_or(config.dark);
        config.colors = colors;
        config.user_themes = user_themes;
        problems.extend(found);

        let (editor, mut problems) = string(EDITOR, file.editor, problems);
        if let Some(editor) = editor {
            if editor.trim().is_empty() {
                problems.push(Problem::of_key(
                    EDITOR,
                    format!("{EDITOR} must not be empty"),
                ));
            } else {
                let unknown: Vec<Problem> = editor::placeholder_problems(&editor)
                    .map(|problem| Problem::of_key(EDITOR, format!("{EDITOR}: {problem}")))
                    .collect();
                if unknown.is_empty() {
                    config.editor = Some(editor);
                }
                problems.extend(unknown);
            }
        }
        let words = |value: &toml::Value| {
            value
                .as_array()?
                .iter()
                .map(|word| word.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        };
        let (shell, mut problems) = typed(SHELL, file.shell, SHELL_WORDS, words, problems);
        if let Some(words) = shell {
            let mut words = words.into_iter();
            match words.next().filter(|program| !program.trim().is_empty()) {
                Some(program) => {
                    config.shell = Some(Shell {
                        program,
                        args: words.collect(),
                    });
                }
                None => problems.push(Problem::of_key(SHELL, SHELL_WITHOUT_PROGRAM)),
            }
        }
        let (shell_integration, problems) =
            switch(SHELL_INTEGRATION, file.shell_integration, problems);
        if shell_integration == Some(false) {
            config.shell_integration = ShellIntegration::Off;
        }
        let (option_as_meta, problems) = switch(OPTION_AS_META, file.option_as_meta, problems);
        if option_as_meta == Some(true) {
            config.option_key = OptionKey::Meta;
        }
        let (check_for_updates, mut problems) =
            switch(CHECK_FOR_UPDATES, file.check_for_updates, problems);
        if let Some(check_for_updates) = check_for_updates {
            config.check_for_updates = check_for_updates;
        }
        if let Some(value) = file.notify_after_seconds {
            match notify_after(&value) {
                Some(notify_after) => config.notify_after = notify_after,
                None => problems.push(Problem::of_key(
                    NOTIFY_AFTER_SECONDS,
                    format!(
                        "{NOTIFY_AFTER_SECONDS} must be a whole number from 0 to \
                         {NOTIFY_AFTER_MAX_SECONDS}, not {}",
                        as_written(&value)
                    ),
                )),
            }
        }
        if let Some(lines) = file.scrollback {
            match usize::try_from(lines)
                .ok()
                .filter(|lines| SCROLLBACK_RANGE.contains(lines))
            {
                Some(lines) => config.scrollback = lines,
                None => problems.push(range_problem(SCROLLBACK, lines, SCROLLBACK_RANGE)),
            }
        }
        let cursor = file.cursor.unwrap_or_default();
        if let Some(value) = cursor.shape {
            match value.as_str().and_then(cursor::Shape::from_name) {
                Some(shape) => config.cursor.shape = shape,
                None => problems.push(Problem::of_key(
                    CURSOR_SHAPE,
                    format!(
                        "{CURSOR_SHAPE} must be {}, not {}",
                        spoken_list(&cursor::Shape::ALL.map(cursor::Shape::name), "or"),
                        as_written(&value)
                    ),
                )),
            }
        }
        let (blink, mut problems) = switch(CURSOR_BLINK, cursor.blink, problems);
        if let Some(blink) = blink {
            config.cursor.blink = blink;
        }
        let (env, env_problems) = env(file.env.unwrap_or_default());
        config.env = env;
        problems.extend(env_problems);

        let (keys, key_problems) = file.keys.unwrap_or_default().into_iter().fold(
            (config.keys, Vec::new()),
            |(mut keys, mut problems), (name, typed)| {
                match Command::from_name(&name) {
                    None => problems.push(Problem::of_key(
                        KEYS,
                        format!("{KEYS}: there is no command named {name}"),
                    )),
                    Some(command) if typed.is_empty() => {
                        keys.remove(&command);
                    }
                    Some(command) => {
                        problems.extend(key_problem(&name, &typed, platform));
                        keys.insert(command, typed);
                    }
                }
                (keys, problems)
            },
        );
        config.keys = keys;
        problems.extend(key_problems);
        problems.extend(config.conflicts(platform));

        if problems.is_empty() {
            Ok(config)
        } else {
            Err(ConfigError { problems })
        }
    }

    /// The config, when its `shell` names a program that `is_program`, the caller's look at
    /// the file system, finds. A config without `shell` needs no look.
    ///
    /// # Errors
    ///
    /// Returns the problem that the shell program is neither a file that can run nor a
    /// program on PATH.
    pub(crate) fn with_shell_found(
        self,
        is_program: impl FnOnce(&str) -> bool,
    ) -> Result<Config, ConfigError> {
        match &self.shell {
            Some(shell) if !is_program(&shell.program) => Err(ConfigError {
                problems: vec![Problem::of_key(
                    SHELL,
                    format!(
                        "{SHELL}: {} is neither a file that can run nor a program on PATH",
                        shell.program
                    ),
                )],
            }),
            Some(_) | None => Ok(self),
        }
    }

    /// Whether the file sets the dotted `key`, such as `font.size`. A key that the file leaves
    /// out has its default.
    pub(crate) fn sets(&self, key: &str) -> bool {
        let mut parts = key.split('.');
        parts
            .next()
            .and_then(|first| self.file.get(first))
            .and_then(|value| parts.try_fold(value, |table, part| table.get(part)))
            .is_some()
    }

    /// The name of the theme in use for `appearance`.
    pub(crate) fn theme_name(&self, appearance: Appearance) -> &str {
        match appearance {
            Appearance::Light => &self.light_name,
            Appearance::Dark => &self.dark_name,
        }
    }

    /// The names of the themes for `appearance`: the built-in ones, then the user's own.
    pub(crate) fn theme_names(&self, appearance: Appearance) -> Vec<&str> {
        themes::names(appearance, &self.user_themes)
    }

    /// Whether the theme named `name` for `appearance` is one of the user's theme files.
    pub(crate) fn is_own_theme(&self, name: &str, appearance: Appearance) -> bool {
        themes::is_own(name, appearance, &self.user_themes)
    }

    /// The colors of the theme named `name` for `appearance`, with the `[colors]` table on
    /// top, as they would show with that theme in use, or `None` when there is no such theme.
    pub(crate) fn theme(&self, name: &str, appearance: Appearance) -> Option<Theme> {
        themes::find(name, appearance, &self.user_themes)
            .map(|theme| self.colors.over(appearance, theme))
    }

    /// The key bound to `command`, as the file writes it, or `None` when it has none.
    pub(crate) fn keys(&self, command: Command) -> Option<&str> {
        self.keys.get(&command).map(String::as_str)
    }

    /// The key of `command` as the palette and the context menu show it, or `None` for a
    /// command without a key.
    pub(crate) fn key_label(&self, command: Command, platform: Platform) -> Option<KeyLabel> {
        self.keys(command).map(|keys| key_label(keys, platform))
    }

    /// The keys of the four focus commands, as the welcome and the keys bar show them. When
    /// they are one set of modifiers with the four arrows, as by default, they show as one
    /// label, such as `⌥⌘←↓↑→`, and otherwise each shows.
    pub(crate) fn focus_key_labels(&self, platform: Platform) -> Vec<KeyLabel> {
        let bound: Vec<&str> = FOCUS_ARROWS
            .iter()
            .filter_map(|(direction, _)| self.keys(Command::Focus(*direction)))
            .collect();
        let shared = bound.len() == FOCUS_ARROWS.len()
            && bound
                .iter()
                .zip(FOCUS_ARROWS)
                .map(|(keys, (_, arrow))| held_with(keys, arrow, platform))
                .collect::<Option<Vec<_>>>()
                .is_some_and(|all| all.windows(2).all(|pair| pair[0] == pair[1]));
        match bound.first() {
            Some(first) if shared => {
                vec![key_label(first, platform).with_key(FOCUS_ARROW_SYMBOLS)]
            }
            Some(_) | None => bound.iter().map(|keys| key_label(keys, platform)).collect(),
        }
    }

    /// The commands that have a key, with the key as the file writes it.
    pub(crate) fn bindings(&self) -> impl Iterator<Item = (Command, &str)> {
        self.keys
            .iter()
            .map(|(command, keys)| (*command, keys.as_str()))
    }

    /// Two commands with the same key, of which only one could run.
    fn conflicts(&self, platform: Platform) -> Vec<Problem> {
        let parsed: Vec<(Command, &str, Vec<Stroke>)> = self
            .bindings()
            .filter_map(|(command, keys)| Some((command, keys, parse_keys(keys, platform)?)))
            .collect();
        parsed
            .iter()
            .enumerate()
            .flat_map(|(index, (command, keys, strokes))| {
                parsed[..index]
                    .iter()
                    .filter(move |(first, _, other)| {
                        other == strokes && first.scope().overlaps(command.scope())
                    })
                    .map(move |(first, _, _)| {
                        Problem::of_key(
                            KEYS,
                            format!(
                                "{KEYS}: {} and {} both have {keys}",
                                first.name(),
                                command.name()
                            ),
                        )
                    })
            })
            .collect()
    }
}

/// The problem with `keys`, the key that the `keys` table binds to the command `name`, or
/// `None` when the app can bind it.
fn key_problem(name: &str, keys: &str, platform: Platform) -> Option<Problem> {
    let key = format!("{KEYS}.{name}");
    if parse_keys(keys, platform).is_none() {
        let text = format!("{key}: {keys} is not a key");
        return Some(Problem::of_key(key, text));
    }
    let problem = match platform {
        Platform::Linux => shifted_digit(keys),
        // GPUI on Windows loads a binding through the keyboard layout, so `ctrl-shift-1`
        // becomes the `ctrl-!` that it reports for Ctrl+Shift+1.
        Platform::Windows => altgr_chord(keys),
        Platform::MacOs => None,
    };
    problem.map(|problem| {
        let text = format!("{key}: {problem}");
        Problem::of_key(key, text)
    })
}

/// Windows reports `AltGr` as Ctrl+Alt, so a keystroke of Ctrl+Alt and a key that types a
/// character takes what `AltGr` and that key type on many layouts (`docs/design.md`,
/// Keyboard). Returns the problem with the first such keystroke in `keys`.
fn altgr_chord(keys: &str) -> Option<String> {
    keys.split_whitespace().find_map(|source| {
        let stroke = parse_stroke(source, Platform::Windows)?;
        let types_a_character = stroke.key.chars().count() == 1;
        (stroke.ctrl && stroke.alt && types_a_character).then(|| {
            format!(
                "Windows reports AltGr as Ctrl+Alt, so {source} takes the character that AltGr \
                 and {} type on some layouts, such as @ from AltGr+2 on a Swedish layout. Use a \
                 key without Ctrl+Alt.",
                stroke.key
            )
        })
    })
}

/// The config file's path on Windows from the value of `APPDATA`.
fn windows_file_path(app_data: Option<OsString>) -> PathBuf {
    PathBuf::from(app_data.unwrap_or_else(|| "/".into()))
        .join("ruta")
        .join("config.toml")
}

/// The config file's path from the values of `HOME` and `XDG_CONFIG_HOME`.
fn file_path(home: Option<OsString>, config_home: Option<OsString>) -> PathBuf {
    // The XDG spec says to ignore a relative path. On macOS and Linux a path with a root is
    // absolute. `is_absolute` also wants a drive on Windows, and the rule is tested there too.
    let folder = match config_home.filter(|folder| Path::new(folder).has_root()) {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(home.unwrap_or_else(|| "/".into())).join(".config"),
    };
    folder.join("ruta").join("config.toml")
}

/// The focus keys in the order the welcome and the keys bar show them, with the name of each
/// one's arrow key.
const FOCUS_ARROWS: [(Direction, &str); 4] = [
    (Direction::Left, "left"),
    (Direction::Down, "down"),
    (Direction::Up, "up"),
    (Direction::Right, "right"),
];

/// What shows in place of one arrow when the four focus keys share their modifiers.
const FOCUS_ARROW_SYMBOLS: &str = "←↓↑→";

/// The key as the palette shows it: `⇧⌘P` on macOS and `Ctrl+Shift+P` on Linux and Windows,
/// with a cap for each modifier and for the key.
pub(crate) fn key_label(keys: &str, platform: Platform) -> KeyLabel {
    let whole = || KeyLabel {
        text: keys.to_string(),
        caps: std::iter::once(0..keys.len()).collect(),
    };
    let Some(strokes) = parse_keys(keys, platform) else {
        return whole();
    };
    if strokes.is_empty() {
        return whole();
    }
    // Each part with whether a space comes before it, which starts a later keystroke of a
    // sequence, and whether it names a modifier.
    let parts = strokes.iter().enumerate().flat_map(|(index, stroke)| {
        let modifiers = stroke
            .modifier_names(platform)
            .map(|name| (Cow::Borrowed(name), true));
        let key = std::iter::once((Cow::Owned(stroke.key_name(platform)), false));
        modifiers
            .chain(key)
            .enumerate()
            .map(move |(position, (part, is_modifier))| {
                (index > 0 && position == 0, part, is_modifier)
            })
    });
    let (text, caps) = parts.fold(
        (String::new(), Vec::new()),
        |(mut text, mut caps), (after_space, part, is_modifier)| {
            if after_space {
                text.push(' ');
            }
            let start = text.len();
            text.push_str(&part);
            // The plus sign after a modifier on Linux and Windows lies between two caps.
            let shown = if is_modifier {
                part.trim_end_matches('+')
            } else {
                &part
            };
            caps.push(start..start + shown.len());
            (text, caps)
        },
    );
    KeyLabel { text, caps }
}

/// What `keys` holds down with its last key when that key is `key`: the modifiers of the last
/// keystroke, such as Cmd and Option of `cmd-alt-left`, and the keystrokes of a sequence before
/// it. It compares equal for the same modifiers in any order or spelling, as GPUI reads them.
/// `None` when `keys` doesn't end in `key`.
fn held_with(keys: &str, key: &str, platform: Platform) -> Option<impl Eq> {
    let mut strokes = parse_keys(keys, platform)?;
    let last = strokes.last_mut()?;
    if last.key != key {
        return None;
    }
    last.key.clear();
    Some(strokes)
}

/// A key as the app writes it, such as `⇧⌘P`. The views draw it as key caps: one cap per
/// modifier and one for the key (`docs/design.md`, Look).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyLabel {
    text: String,
    /// Where each cap's text lies in `text`, in the order the caps show. The plus signs of
    /// Linux and Windows and the space between the keystrokes of a sequence lie between them.
    caps: Vec<Range<usize>>,
}

impl KeyLabel {
    /// The whole label, such as `⇧⌘P`, for a tooltip that names a key.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    /// The text of each cap, such as `⇧`, `⌘` and `P`, or `Ctrl`, `Shift` and `P`. The views
    /// draw them on every frame, so they are borrowed.
    pub(crate) fn caps(&self) -> impl Iterator<Item = &str> {
        self.caps.iter().map(|cap| &self.text[cap.clone()])
    }

    /// The label of the modifiers alone, such as `⌘` from `⌘A`.
    #[must_use]
    pub(crate) fn without_key(mut self) -> KeyLabel {
        if let Some(last) = self.caps.pop() {
            self.text.truncate(last.start);
        }
        self
    }

    /// The label with `key` in place of its last key, such as `⌘click` from `⌘A`.
    #[must_use]
    pub(crate) fn with_key(mut self, key: &str) -> KeyLabel {
        let start = self.caps.last().map_or(self.text.len(), |cap| cap.start);
        self.text.truncate(start);
        self.text.push_str(key);
        self.caps.pop();
        self.caps.push(start..self.text.len());
        self
    }
}

#[cfg(test)]
impl PartialEq<&str> for KeyLabel {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

/// GPUI on Linux reports Shift and a digit as the symbol that they type, so a keystroke like
/// `ctrl-shift-1` never matches. Returns the problem with the first such keystroke in `keys`.
fn shifted_digit(keys: &str) -> Option<String> {
    const US_SYMBOLS: [char; 10] = [')', '!', '@', '#', '$', '%', '^', '&', '*', '('];
    keys.split_whitespace().find_map(|stroke| {
        let (modifiers, key) = stroke.rsplit_once('-')?;
        let digit = key.parse::<usize>().ok().filter(|_| key.len() == 1)?;
        let is_shift = |modifier: &&str| modifier.eq_ignore_ascii_case("shift");
        let modifiers: Vec<&str> = modifiers.split('-').collect();
        if !modifiers.iter().any(is_shift) {
            return None;
        }
        let mut others: Vec<String> = modifiers
            .into_iter()
            .filter(|modifier| !is_shift(modifier))
            .map(String::from)
            .collect();
        let example = others
            .iter()
            .cloned()
            .chain([US_SYMBOLS[digit].to_string()])
            .collect::<Vec<_>>()
            .join("-");
        if !others
            .iter()
            .any(|modifier| modifier.eq_ignore_ascii_case("alt"))
        {
            others.push("alt".into());
        }
        others.push(key.into());
        let instead = others.join("-");
        Some(format!(
            "Linux reports {stroke} as the symbol that Shift and {key} type, such as {example} on \
             a US layout, so it never matches. Use {instead} instead."
        ))
    })
}

/// One keystroke, with the modifiers in a fixed order so that two spellings compare equal.
// Each modifier key is down or up on its own, so one bool per key is the plain model.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stroke {
    ctrl: bool,
    alt: bool,
    shift: bool,
    /// Cmd on macOS, Super on Linux and Win on Windows.
    platform: bool,
    function: bool,
    key: String,
}

const NAMED_KEYS: [&str; 15] = [
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "pageup",
    "pagedown",
    "enter",
    "escape",
    "tab",
    "space",
    "backspace",
    "delete",
    "insert",
];

/// Reads keystrokes separated by spaces, in the syntax of GPUI's `Keystroke::parse`.
/// Returns `None` if one of them is not a key.
fn parse_keys(keys: &str, platform: Platform) -> Option<Vec<Stroke>> {
    let strokes: Option<Vec<Stroke>> = keys
        .split_whitespace()
        .map(|stroke| parse_stroke(stroke, platform))
        .collect();
    strokes.filter(|strokes| !strokes.is_empty())
}

fn parse_stroke(source: &str, platform: Platform) -> Option<Stroke> {
    let empty = Stroke {
        ctrl: false,
        alt: false,
        shift: false,
        platform: false,
        function: false,
        key: String::new(),
    };
    // A trailing `-` is the minus key, as in `cmd--`.
    let (modifiers, key) = match source.strip_suffix("--") {
        Some(modifiers) => (modifiers, "-"),
        None => match source.rsplit_once('-') {
            Some((modifiers, key)) => (modifiers, key),
            None => ("", source),
        },
    };
    let stroke = modifiers
        .split('-')
        .filter(|_| !modifiers.is_empty())
        .try_fold(empty, |stroke, modifier| {
            with_modifier(stroke, modifier, platform)
        })?;
    let mut characters = key.chars();
    let single = match (characters.next(), characters.next()) {
        (Some(character), None) => Some(character),
        _ => None,
    };
    let (key, shifted) = match single {
        Some(character) if character.is_ascii_uppercase() => {
            (character.to_ascii_lowercase().to_string(), true)
        }
        Some(character) if !character.is_whitespace() => (character.to_string(), false),
        _ => {
            let key = key.to_ascii_lowercase();
            let function_key = key
                .strip_prefix('f')
                .and_then(|number| number.parse::<u8>().ok())
                .is_some_and(|number| (1..=35).contains(&number));
            if !(NAMED_KEYS.contains(&key.as_str()) || function_key) {
                return None;
            }
            (key, false)
        }
    };
    Some(Stroke {
        shift: stroke.shift || shifted,
        key,
        ..stroke
    })
}

/// `stroke` with the modifier key that `modifier` names held down, or `None` when it names
/// none.
#[must_use]
fn with_modifier(stroke: Stroke, modifier: &str, platform: Platform) -> Option<Stroke> {
    let stroke = match (modifier.to_ascii_lowercase().as_str(), platform) {
        ("ctrl", _) | ("secondary", Platform::Linux | Platform::Windows) => Stroke {
            ctrl: true,
            ..stroke
        },
        ("alt", _) => Stroke {
            alt: true,
            ..stroke
        },
        ("shift", _) => Stroke {
            shift: true,
            ..stroke
        },
        ("fn", _) => Stroke {
            function: true,
            ..stroke
        },
        ("cmd" | "super" | "win", _) | ("secondary", Platform::MacOs) => Stroke {
            platform: true,
            ..stroke
        },
        _ => return None,
    };
    Some(stroke)
}

impl Stroke {
    /// Each modifier in the order it comes before the key: `⇧` and `⌘` on macOS, and `Ctrl+`
    /// and `Shift+` on Linux and Windows.
    fn modifier_names(&self, platform: Platform) -> impl Iterator<Item = &'static str> {
        let names = match platform {
            Platform::MacOs => [
                (self.function, "fn"),
                (self.ctrl, "⌃"),
                (self.alt, "⌥"),
                (self.shift, "⇧"),
                (self.platform, "⌘"),
            ],
            Platform::Linux => [
                (self.ctrl, "Ctrl+"),
                (self.shift, "Shift+"),
                (self.alt, "Alt+"),
                (self.platform, "Super+"),
                (self.function, "Fn+"),
            ],
            Platform::Windows => [
                (self.ctrl, "Ctrl+"),
                (self.shift, "Shift+"),
                (self.alt, "Alt+"),
                (self.platform, "Win+"),
                (self.function, "Fn+"),
            ],
        };
        names
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| name)
    }

    fn key_name(&self, platform: Platform) -> String {
        match platform {
            Platform::MacOs => match self.key.as_str() {
                "left" => "←".to_string(),
                "right" => "→".into(),
                "up" => "↑".into(),
                "down" => "↓".into(),
                "enter" => "↩".into(),
                "escape" => "⎋".into(),
                "tab" => "⇥".into(),
                "backspace" => "⌫".into(),
                "delete" => "⌦".into(),
                key => word(key),
            },
            Platform::Linux | Platform::Windows => word(&self.key),
        }
    }
}

/// A key's name as a word, as `docs/design.md` writes it: `Home`, `F1` and `PageUp`.
fn word(key: &str) -> String {
    match key {
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        key => capitalized(key),
    }
}

fn capitalized(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The problem with `theme.light` or `theme.dark` when `name` is not a theme for
/// `appearance`, with the names that are.
fn theme_problem(name: &str, appearance: Appearance, user_themes: &[ThemeFile]) -> Problem {
    let (key, word) = (appearance.theme_key(), appearance.name());
    let list = spoken_list(&themes::names(appearance, user_themes), "and");
    Problem::of_key(
        key,
        format!("{key}: {name} is not a theme for {word}. The themes for {word} are {list}."),
    )
}

/// `names` as a sentence lists them, as in "a, b and c" with `conjunction` "and".
fn spoken_list(names: &[&str], conjunction: &str) -> String {
    match names.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, earlier)) => format!("{} {conjunction} {last}", earlier.join(", ")),
        None => String::new(),
    }
}

/// The number that `value` holds, an integer or a float.
// Every other TOML value is no number.
#[allow(clippy::wildcard_enum_match_arm)]
fn number(value: &toml::Value) -> Option<f64> {
    match value {
        toml::Value::Integer(whole) => Some(*whole as f64),
        toml::Value::Float(number) => Some(*number),
        _ => None,
    }
}

/// The run time that `notify-after-seconds` sets with `value`, or `None` when it isn't a
/// whole number of seconds from 0 to `NOTIFY_AFTER_MAX_SECONDS`.
fn notify_after(value: &toml::Value) -> Option<Duration> {
    let seconds = u64::try_from(value.as_integer()?).ok()?;
    (seconds <= NOTIFY_AFTER_MAX_SECONDS).then(|| Duration::from_secs(seconds))
}

/// `value` as a problem quotes it: a string's text, and anything else as TOML writes it.
// TOML writes every value but a string the way the user wrote it.
#[allow(clippy::wildcard_enum_match_arm)]
fn as_written(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The variables of the `[env]` table that are a name and a string, and the problem with each
/// variable that isn't.
// Every TOML value but a string is the same problem.
#[allow(clippy::wildcard_enum_match_arm)]
fn env(table: BTreeMap<String, toml::Value>) -> (BTreeMap<String, String>, Vec<Problem>) {
    table.into_iter().fold(
        (BTreeMap::new(), Vec::new()),
        |(mut env, mut problems), (name, value)| {
            match value {
                _ if name.is_empty() => {
                    problems.push(Problem::of_key(
                        ENV,
                        format!(r#"{ENV}: a variable needs a name, as in EDITOR = "hx""#),
                    ));
                }
                _ if name.contains('=') => problems.push(Problem::of_key(
                    ENV,
                    format!("{ENV}: {name} is not a variable's name, because a name holds no ="),
                )),
                toml::Value::String(text) => {
                    env.insert(name, text);
                }
                other => problems.push(Problem::of_key(
                    format!("{ENV}.{name}"),
                    format!("{ENV}.{name} must be a string, not {}", as_written(&other)),
                )),
            }
            (env, problems)
        },
    )
}

/// What `read` finds in `value`, the value of `key` in the file, with the `problems` found so
/// far. When `read` finds nothing, the problems gain one that names the key and says what its
/// value `must_be`. The file's table holds such a key as a `toml::Value`, so a value of another
/// type is a problem of the key and not of the whole file.
fn typed<T>(
    key: &str,
    value: Option<toml::Value>,
    must_be: &str,
    read: impl FnOnce(&toml::Value) -> Option<T>,
    mut problems: Vec<Problem>,
) -> (Option<T>, Vec<Problem>) {
    let Some(value) = value else {
        return (None, problems);
    };
    let found = read(&value);
    if found.is_none() {
        problems.push(Problem::of_key(
            key,
            format!("{key} must be {must_be}, not {}", as_written(&value)),
        ));
    }
    (found, problems)
}

/// The text of `value`, the value of `key`, with `problems` and the problem that it is no
/// string.
fn string(
    key: &str,
    value: Option<toml::Value>,
    problems: Vec<Problem>,
) -> (Option<String>, Vec<Problem>) {
    let text = |value: &toml::Value| value.as_str().map(str::to_string);
    typed(key, value, "a string", text, problems)
}

/// The switch of `value`, the value of `key`, with `problems` and the problem that it is
/// neither true nor false.
fn switch(
    key: &str,
    value: Option<toml::Value>,
    problems: Vec<Problem>,
) -> (Option<bool>, Vec<Problem>) {
    typed(key, value, "true or false", toml::Value::as_bool, problems)
}

/// The problem with `value`, the value of `key`, which must lie in `range`.
fn range_problem(key: &str, value: i64, range: RangeInclusive<impl fmt::Display>) -> Problem {
    Problem::of_key(
        key,
        format!(
            "{key} must be from {} to {}, not {value}",
            range.start(),
            range.end()
        ),
    )
}

/// The problem with `text` that `error` names, with its line when it has one.
pub(crate) fn toml_problem(text: &str, error: &toml::de::Error) -> String {
    let message = error.message().trim_end();
    match error.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message.to_string(),
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct File {
    grid: Option<GridTable>,
    font: Option<FontTable>,
    theme: Option<ThemeTable>,
    // `toml::Value`, so a value of another type is a problem that names the key, as a value
    // that the check refuses is. Every key that the settings sheet shows is a `toml::Value`
    // for this reason.
    #[serde(rename = "theme-mode")]
    theme_mode: Option<toml::Value>,
    colors: Option<ColorsTable>,
    keys: Option<BTreeMap<String, String>>,
    editor: Option<toml::Value>,
    shell: Option<toml::Value>,
    #[serde(rename = "shell-integration")]
    shell_integration: Option<toml::Value>,
    #[serde(rename = "option-as-meta")]
    option_as_meta: Option<toml::Value>,
    #[serde(rename = "check-for-updates")]
    check_for_updates: Option<toml::Value>,
    #[serde(rename = "notify-after-seconds")]
    notify_after_seconds: Option<toml::Value>,
    scrollback: Option<i64>,
    cursor: Option<CursorTable>,
    // `toml::Value` for the reason of `theme_mode`.
    env: Option<BTreeMap<String, toml::Value>>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GridTable {
    columns: Option<i64>,
    rows: Option<i64>,
}

// `toml::Value` for the reason of `File::theme_mode`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ThemeTable {
    light: Option<toml::Value>,
    dark: Option<toml::Value>,
}

// `toml::Value` for the reason of `File::theme_mode`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct CursorTable {
    shape: Option<toml::Value>,
    blink: Option<toml::Value>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FontTable {
    // `toml::Value` for the reason of `File::theme_mode`.
    family: Option<toml::Value>,
    size: Option<toml::Value>,
    fallbacks: Option<Vec<String>>,
    ligatures: Option<bool>,
}

#[cfg(test)]
mod tests;
