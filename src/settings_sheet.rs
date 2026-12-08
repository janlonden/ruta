//! The rows of the settings sheet, its query and selection, the value each row shows, and what
//! Enter and a typed value ask of the sheet, from `docs/design.md`, section "Settings sheet".
//! This module is in the pure core. A row is a key of the config file, and a later key gets
//! its row by a variant of `Setting` and an arm in each `match` on it.

use std::sync::{Arc, LazyLock};

use crate::command::Platform;
use crate::config::{self, Config};
use crate::font_size;
use crate::keys::OptionKey;
use crate::list::List;
use crate::shell_program::Shell;
use crate::themes::{Appearance, ThemeMode};

/// A key of the config file that the sheet shows as a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    FontFamily,
    FontSize,
    ThemeMode,
    ThemeLight,
    ThemeDark,
    Shell,
    OptionAsMeta,
    Editor,
    CheckForUpdates,
}

/// A setting's key in the config file, its label in the sheet, and the line that explains it
/// under the list.
struct Description {
    key: &'static str,
    label: &'static str,
    about: &'static str,
}

impl Setting {
    /// Every setting, in the order of the sheet's rows.
    pub(crate) const ALL: [Setting; 9] = [
        Setting::FontFamily,
        Setting::FontSize,
        Setting::ThemeMode,
        Setting::ThemeLight,
        Setting::ThemeDark,
        Setting::Shell,
        Setting::OptionAsMeta,
        Setting::Editor,
        Setting::CheckForUpdates,
    ];

    /// The dotted key in the config file, such as `font.size`.
    pub(crate) fn key(self) -> &'static str {
        self.describe().key
    }

    /// The text at the left of the row.
    pub(crate) fn label(self) -> &'static str {
        self.describe().label
    }

    /// The line under the list that explains the setting while its row is selected.
    pub(crate) fn about(self) -> &'static str {
        self.describe().about
    }

    /// Whether the setting does anything on `platform`. Only macOS has an Option key.
    fn applies_on(self, platform: Platform) -> bool {
        match self {
            Setting::OptionAsMeta => platform == Platform::MacOs,
            Setting::FontFamily
            | Setting::FontSize
            | Setting::ThemeMode
            | Setting::ThemeLight
            | Setting::ThemeDark
            | Setting::Shell
            | Setting::Editor
            | Setting::CheckForUpdates => true,
        }
    }

    fn describe(self) -> Description {
        match self {
            Setting::FontFamily => Description {
                key: config::FONT_FAMILY,
                label: "Font",
                about: "The one monospace font that draws everything.",
            },
            Setting::FontSize => Description {
                key: config::FONT_SIZE,
                label: "Font size",
                about: &FONT_SIZE_ABOUT,
            },
            Setting::ThemeMode => Description {
                key: config::THEME_MODE,
                label: "Appearance",
                about: "system follows the system's light or dark, and light and dark force one.",
            },
            Setting::ThemeLight => Description {
                key: Appearance::Light.theme_key(),
                label: "Theme for light",
                about: "The colors while light shows. Enter opens the list of themes, and the \
                        window shows each one as it is selected.",
            },
            Setting::ThemeDark => Description {
                key: Appearance::Dark.theme_key(),
                label: "Theme for dark",
                about: "The colors while dark shows. Enter opens the list of themes, and the \
                        window shows each one as it is selected.",
            },
            Setting::Shell => Description {
                key: config::SHELL,
                label: "Shell",
                about: "A program and its arguments. A change applies to the next new terminal.",
            },
            Setting::OptionAsMeta => Description {
                key: config::OPTION_AS_META,
                label: "Option as Meta",
                about: "Option and a key send ESC and the key, as Alt does on Linux.",
            },
            Setting::Editor => Description {
                key: config::EDITOR,
                label: "Editor",
                about: "The command of \"Open in editor\". {file}, {line} and {column} stand for \
                        the place to open.",
            },
            Setting::CheckForUpdates => Description {
                key: config::CHECK_FOR_UPDATES,
                label: "Check for updates",
                about: "Whether an installed Ruta looks for a new release.",
            },
        }
    }
}

/// The line under the list while the row of the font size is selected.
static FONT_SIZE_ABOUT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "In pixels, from {} to {}. The font size keys change it on top of this.",
        font_size::MIN,
        font_size::MAX
    )
});

/// The line under the list while the row of the config file is selected.
pub(crate) const OPEN_CONFIG_ABOUT: &str =
    "The keys, the colors, the grid size and the font's fallbacks are set in the file.";

/// A row of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Setting(Setting),
    /// The pill "Open the config file" under the list, which the keyboard reaches after the
    /// last setting.
    OpenConfig,
}

/// The rows that match the query, and the selected one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sheet {
    platform: Platform,
    rows: Vec<Row>,
    selected: usize,
}

/// An empty sheet, which only holds a view's place while a method takes its sheet by value.
impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            platform: Platform::current(),
            rows: Vec::new(),
            selected: 0,
        }
    }
}

impl Sheet {
    /// Every row that applies on `platform`, with the first selected.
    pub(crate) fn new(platform: Platform) -> Sheet {
        Sheet {
            platform,
            rows: Vec::new(),
            selected: 0,
        }
        .with_query("")
    }

    /// The sheet with the settings whose label, key or explanation holds `query` in any case,
    /// then the row of the config file, which every query keeps. The first row is selected.
    #[must_use]
    pub(crate) fn with_query(self, query: &str) -> Sheet {
        let query = query.trim().to_lowercase();
        let rows = Setting::ALL
            .into_iter()
            .filter(|setting| setting.applies_on(self.platform))
            .filter(|setting| {
                [setting.label(), setting.key(), setting.about()]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
            })
            .map(Row::Setting)
            .chain([Row::OpenConfig])
            .collect();
        Sheet {
            rows,
            selected: 0,
            ..self
        }
    }

    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub(crate) fn selected_index(&self) -> usize {
        self.selected
    }

    /// The selected row. The row of the config file is always there, so one is.
    pub(crate) fn selected(&self) -> Row {
        self.rows
            .get(self.selected)
            .copied()
            .unwrap_or(Row::OpenConfig)
    }

    /// The sheet with `row` selected, as a click on it selects it.
    #[must_use]
    pub(crate) fn select(self, row: Row) -> Sheet {
        let selected = self
            .rows
            .iter()
            .position(|shown| *shown == row)
            .unwrap_or(self.selected);
        Sheet { selected, ..self }
    }
}

impl List for Sheet {
    type Choice = Row;

    fn select_next(self) -> Self {
        let selected = (self.selected + 1) % self.rows.len().max(1);
        Sheet { selected, ..self }
    }

    fn select_previous(self) -> Self {
        let count = self.rows.len().max(1);
        let selected = (self.selected + count - 1) % count;
        Sheet { selected, ..self }
    }

    fn chosen(&self) -> Option<Row> {
        Some(self.selected())
    }
}

/// What a row shows at its right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The text in an `Arc`, which the sheet draws on every frame without a copy.
    Text(Arc<str>),
    /// A value of a few, as the file writes them, and the current one. Enter writes the next.
    Choice {
        options: Vec<&'static str>,
        current: usize,
    },
}

/// The two values of a switch, in the order Enter moves through them.
const OFF_ON: [&str; 2] = ["off", "on"];

/// The position of `mode` in `ThemeMode::ALL`, the order that Enter moves through.
fn mode_index(mode: ThemeMode) -> usize {
    ThemeMode::ALL
        .iter()
        .position(|each| *each == mode)
        .unwrap_or_default()
}

/// The value of a row, and whether the file leaves its key out so its default applies, which
/// the sheet draws dim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Value {
    pub(crate) shown: Shown,
    pub(crate) is_default: bool,
}

impl Value {
    pub(crate) fn text(text: &str, is_default: bool) -> Value {
        Value {
            shown: Shown::Text(text.into()),
            is_default,
        }
    }

    pub(crate) fn switch(on: bool, is_default: bool) -> Value {
        Value::choice(&OFF_ON, usize::from(on), is_default)
    }

    pub(crate) fn choice(options: &[&'static str], current: usize, is_default: bool) -> Value {
        Value {
            shown: Shown::Choice {
                options: options.to_vec(),
                current,
            },
            is_default,
        }
    }

    /// The text that a field starts with when the row is edited.
    pub(crate) fn as_text(&self) -> &str {
        match &self.shown {
            Shown::Text(text) => text,
            Shown::Choice { options, current } => options.get(*current).copied().unwrap_or(""),
        }
    }
}

/// The values that apply when the config file leaves out a key whose default `Config` doesn't
/// hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Defaults {
    /// The login shell that a new terminal runs without `shell`.
    shell: Shell,
    /// The editor command without `editor`.
    editor: String,
}

impl Defaults {
    pub(crate) fn new(shell: Shell, editor: &str) -> Defaults {
        Defaults {
            shell,
            editor: editor.to_string(),
        }
    }
}

/// The value of `setting` in `config`, the last good settings.
pub(crate) fn value(setting: Setting, config: &Config, defaults: &Defaults) -> Value {
    let is_default = !config.sets(setting.key());
    match setting {
        Setting::FontFamily => {
            Value::text(config::font_family_name(&config.font_family), is_default)
        }
        Setting::FontSize => Value::text(&config.font_size.to_string(), is_default),
        Setting::ThemeMode => Value::choice(
            &ThemeMode::ALL.map(ThemeMode::name),
            mode_index(config.theme_mode),
            is_default,
        ),
        Setting::ThemeLight => Value::text(config.theme_name(Appearance::Light), is_default),
        Setting::ThemeDark => Value::text(config.theme_name(Appearance::Dark), is_default),
        Setting::Shell => Value::text(
            &shell_text(config.shell.as_ref().unwrap_or(&defaults.shell)),
            is_default,
        ),
        Setting::OptionAsMeta => Value::switch(config.option_key == OptionKey::Meta, is_default),
        Setting::Editor => Value::text(
            config.editor.as_deref().unwrap_or(&defaults.editor),
            is_default,
        ),
        Setting::CheckForUpdates => Value::switch(config.check_for_updates, is_default),
    }
}

/// A shell's program and arguments apart by spaces, with a word that holds a space in double
/// quotes, as `words` reads it back.
fn shell_text(shell: &Shell) -> String {
    std::iter::once(&shell.program)
        .chain(&shell.args)
        .map(|word| {
            if word.contains(char::is_whitespace) {
                format!("\"{word}\"")
            } else {
                word.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The words of `text`, apart by white space. Text in double quotes is one word, spaces
/// included.
fn words(text: &str) -> Vec<String> {
    let (mut words, last, _) = text.chars().fold(
        (Vec::new(), None::<String>, false),
        |(mut words, word, quoted), character| match character {
            '"' => (words, Some(word.unwrap_or_default()), !quoted),
            space if space.is_whitespace() && !quoted => {
                words.extend(word);
                (words, None, false)
            }
            other => {
                let mut word = word.unwrap_or_default();
                word.push(other);
                (words, Some(word), quoted)
            }
        },
    );
    words.extend(last);
    words
}

/// A value that the sheet writes into the config file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Written {
    Text(String),
    Integer(i64),
    Float(f64),
    Bool(bool),
    Words(Vec<String>),
}

impl From<Written> for toml_edit::Value {
    fn from(written: Written) -> toml_edit::Value {
        match written {
            Written::Text(text) => text.into(),
            Written::Integer(number) => number.into(),
            Written::Float(number) => number.into(),
            Written::Bool(on) => on.into(),
            Written::Words(words) => toml_edit::Value::Array(words.into_iter().collect()),
        }
    }
}

/// What Enter on a row asks of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Write(Setting, Written),
    /// A text field takes the row's place, with the row's value.
    Edit(Setting),
    /// "Choose theme" opens on the list of the appearance.
    ChooseTheme(Appearance),
    OpenConfig,
}

/// What Enter on `row` does with the values in `config`: a choice writes its next value, a
/// text starts editing, and the row of the config file opens the file.
pub(crate) fn enter(row: Row, config: &Config) -> Step {
    let Row::Setting(setting) = row else {
        return Step::OpenConfig;
    };
    let written = match setting {
        Setting::ThemeMode => {
            let modes = ThemeMode::ALL;
            let next = modes[(mode_index(config.theme_mode) + 1) % modes.len()];
            Written::Text(next.name().into())
        }
        Setting::OptionAsMeta => Written::Bool(config.option_key != OptionKey::Meta),
        Setting::CheckForUpdates => Written::Bool(!config.check_for_updates),
        Setting::ThemeLight => return Step::ChooseTheme(Appearance::Light),
        Setting::ThemeDark => return Step::ChooseTheme(Appearance::Dark),
        Setting::FontFamily | Setting::FontSize | Setting::Shell | Setting::Editor => {
            return Step::Edit(setting);
        }
    };
    Step::Write(setting, written)
}

/// What the text typed into the field of `setting` asks of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Commit {
    /// The text is the value the row showed, so the file stays as it is.
    Unchanged,
    Write(Written),
    /// The sheet can't write the text as the key's type, and says why next to the field.
    Refused(String),
}

/// What `typed` asks of the sheet when the field of `setting`, which started with `shown`,
/// closes. A text is written as typed, and the config check judges it after the reload, as it
/// judges an edit by hand. Only a font size that is no number is refused here, because the
/// sheet writes a font size as a number (`docs/design.md`, Settings sheet).
pub(crate) fn commit(setting: Setting, typed: &str, shown: &str) -> Commit {
    let typed = typed.trim();
    if typed == shown {
        return Commit::Unchanged;
    }
    match setting {
        Setting::FontSize => font_size(typed),
        Setting::Shell => Commit::Write(Written::Words(words(typed))),
        Setting::FontFamily | Setting::Editor => Commit::Write(Written::Text(typed.into())),
        Setting::ThemeMode
        | Setting::ThemeLight
        | Setting::ThemeDark
        | Setting::OptionAsMeta
        | Setting::CheckForUpdates => Commit::Unchanged,
    }
}

/// A whole size as an integer, so the file reads `size = 14` and not `size = 14.0`.
fn font_size(typed: &str) -> Commit {
    let key = Setting::FontSize.key();
    if typed.is_empty() {
        return Commit::Refused(format!("{key} must be a number"));
    }
    match (typed.parse::<i64>(), typed.parse::<f64>()) {
        (Ok(whole), _) => Commit::Write(Written::Integer(whole)),
        (Err(_), Ok(size)) if size.is_finite() => Commit::Write(Written::Float(size)),
        (Err(_), _) => Commit::Refused(format!("{key} must be a number, not {typed}")),
    }
}

/// The problem of the config file that names `setting`'s key, which the sheet shows next to
/// the row. Each problem of `config` starts with the key it is about, followed by a space or a
/// colon.
pub(crate) fn problem(setting: Setting, problems: &[String]) -> Option<&str> {
    let key = setting.key();
    problems
        .iter()
        .find(|line| {
            line.strip_prefix(key)
                .is_some_and(|rest| rest.starts_with([' ', ':']))
        })
        .map(String::as_str)
}

#[cfg(test)]
mod tests;
