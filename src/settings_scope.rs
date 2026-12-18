//! The rows of the scope Settings, its query and selection, the row whose text field is open and
//! the texts it refused, from `docs/design.md`, section "Settings". Its children hold
//! the value each row shows, what Enter and a typed value ask of the scope, the steps of an edit
//! and the value it writes. This module is in the pure core. A row is a key of the config file,
//! and a later key gets its row by a variant of `Setting` and an arm in each `match` on it.

use std::sync::{Arc, LazyLock};

use crate::command::Platform;
use crate::config;
use crate::font_size;
use crate::list::List;
use crate::themes::Appearance;

mod change;
mod edit;
mod value;
mod written;

use change::{Commit, act_on, commit, enter, is_steppable};
pub(crate) use change::{Part, Step};
pub(crate) use edit::{Answer, Input};
#[cfg(test)]
pub(crate) use value::Value;
#[cfg(test)]
pub(crate) use value::problem;
pub(crate) use value::{Defaults, Drawn, Shown, drawn_of};
use value::{mode_index, value};
pub(crate) use written::Written;

/// A key of the config file that the scope shows as a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    FontFamily,
    FontSize,
    ThemeMode,
    ThemeLight,
    ThemeDark,
    Shell,
    ShellIntegration,
    OptionAsMeta,
    Editor,
    CheckForUpdates,
    NotifyAfterSeconds,
}

/// A setting's key in the config file, its label in the scope, and its explanation in the
/// footer.
struct Description {
    key: &'static str,
    label: &'static str,
    explanation: &'static str,
}

impl Setting {
    /// Every setting, in the order of the scope's rows.
    pub(crate) const ALL: [Setting; 11] = [
        Setting::FontFamily,
        Setting::FontSize,
        Setting::ThemeMode,
        Setting::ThemeLight,
        Setting::ThemeDark,
        Setting::Shell,
        Setting::ShellIntegration,
        Setting::OptionAsMeta,
        Setting::Editor,
        Setting::CheckForUpdates,
        Setting::NotifyAfterSeconds,
    ];

    /// The dotted key in the config file, such as `font.size`.
    pub(crate) fn key(self) -> &'static str {
        self.describe().key
    }

    /// The text at the left of the row.
    pub(crate) fn label(self) -> &'static str {
        self.describe().label
    }

    /// The explanation in the footer that explains the setting while its row is selected.
    pub(crate) fn explanation(self) -> &'static str {
        self.describe().explanation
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
            | Setting::ShellIntegration
            | Setting::Editor
            | Setting::CheckForUpdates
            | Setting::NotifyAfterSeconds => true,
        }
    }

    fn describe(self) -> Description {
        match self {
            Setting::FontFamily => Description {
                key: config::FONT_FAMILY,
                label: "Font",
                explanation: "The one monospace font that draws everything.",
            },
            Setting::FontSize => Description {
                key: config::FONT_SIZE,
                label: "Font size",
                explanation: &FONT_SIZE_EXPLANATION,
            },
            Setting::ThemeMode => Description {
                key: config::THEME_MODE,
                label: "Appearance",
                explanation: "system follows the system's light or dark, and light and dark force one.",
            },
            Setting::ThemeLight => Description {
                key: Appearance::Light.theme_key(),
                label: "Theme for light",
                explanation: "The colors while light shows. Enter opens the list of themes, and the \
                        window shows each one as it is selected.",
            },
            Setting::ThemeDark => Description {
                key: Appearance::Dark.theme_key(),
                label: "Theme for dark",
                explanation: "The colors while dark shows. Enter opens the list of themes, and the \
                        window shows each one as it is selected.",
            },
            Setting::Shell => Description {
                key: config::SHELL,
                label: "Shell",
                explanation: "A program and its arguments. A change applies to the next new terminal.",
            },
            Setting::ShellIntegration => Description {
                key: config::SHELL_INTEGRATION,
                label: "Shell integration",
                explanation: "Whether a new terminal's shell tells Ruta each command's exit status, and \
                        its folder on Windows. A change applies to the next new terminal.",
            },
            Setting::OptionAsMeta => Description {
                key: config::OPTION_AS_META,
                label: "Option as Meta",
                explanation: "Option and a key send ESC and the key, as Alt does on Linux.",
            },
            Setting::Editor => Description {
                key: config::EDITOR,
                label: "Editor",
                explanation: "The command of \"Open in editor\". {file}, {line} and {column} stand for \
                        the place to open.",
            },
            Setting::CheckForUpdates => Description {
                key: config::CHECK_FOR_UPDATES,
                label: "Check for updates",
                explanation: "Whether an installed Ruta looks for a new release.",
            },
            Setting::NotifyAfterSeconds => Description {
                key: config::NOTIFY_AFTER_SECONDS,
                label: "Notify after seconds",
                explanation: &NOTIFY_AFTER_EXPLANATION,
            },
        }
    }
}

/// The explanation in the footer while the row of the font size is selected.
static FONT_SIZE_EXPLANATION: LazyLock<String> = LazyLock::new(|| {
    format!(
        "In pixels, from {} to {}. The font size keys change it on top of this.",
        font_size::MIN,
        font_size::MAX
    )
});

/// The explanation in the footer while the row of `notify-after-seconds` is selected.
static NOTIFY_AFTER_EXPLANATION: LazyLock<String> = LazyLock::new(|| {
    format!(
        "Whole seconds up to {}. A command that ran this long and ends in a terminal without \
         the focus notifies and gets the ended mark. 0 is off.",
        config::NOTIFY_AFTER_MAX_SECONDS
    )
});

/// The explanation in the footer while the row of the config file is selected.
pub(crate) const OPEN_CONFIG_EXPLANATION: &str =
    "The keys, the colors, the grid size and the font's fallbacks are set in the file.";

/// A row of the scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Setting(Setting),
    /// The row "Open the config file", which the keyboard reaches after the
    /// last setting.
    OpenConfig,
}

/// The rows that match the query, the selected one, and where an edit of a row's text stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SettingsScope {
    platform: Platform,
    /// The settings that the query filters: every one, or none in the scope that only holds a
    /// place.
    listed: &'static [Setting],
    rows: Vec<Row>,
    selected: usize,
    /// Present while a row's text field is open.
    editing: Option<Editing>,
    /// Each row whose last typed text the scope didn't write, and why. Such a row is here once,
    /// until its field closes with a text that the scope takes or a reload changes the row. The
    /// problem is in an `Arc`, which the scope draws on every frame without a copy.
    refused: Vec<(Setting, Arc<str>)>,
    /// The numbers that the stepper of a setting wrote and that no reload showed yet. The write
    /// and the reload take a moment, so the next click steps from the last of them.
    stepped: Option<Stepped>,
}

/// The numbers that the stepper of `setting` wrote and that no reload showed yet, the one
/// written last at the end.
#[derive(Clone, Debug, PartialEq)]
struct Stepped {
    setting: Setting,
    written: Vec<f64>,
}

impl Stepped {
    /// The number the next step starts from.
    fn last(&self) -> Option<f64> {
        self.written.last().copied()
    }

    /// The numbers still on their way after the settings changed from `before` to `after`, or
    /// `None` once the file shows the number written last, or a number that no step wrote,
    /// such as one typed into the file or a field. Otherwise a reload that leaves the setting
    /// as it was comes from another change, and the steps stay on their way.
    fn reloaded(self, before: &[Drawn], after: &[Drawn]) -> Option<Stepped> {
        let shown = |rows| drawn_of(rows, self.setting).map(|drawn| &drawn.value.shown);
        let now = shown(after);
        let number = match now {
            Some(Shown::Number(text)) => text.parse::<f64>().ok(),
            Some(Shown::Switch(_) | Shown::Choice { .. } | Shown::Text(_) | Shown::Theme(_))
            | None => None,
        };
        // A plus and a minus whose reloads merge leave the setting as it was, and the file
        // then shows the number written last.
        let is = |written: &f64| number.is_some_and(|number| written.total_cmp(&number).is_eq());
        if self.written.last().is_some_and(is) {
            return None;
        }
        if shown(before) == now {
            return Some(self);
        }
        // A number written twice is on the file from the later write, as the writes keep
        // their order.
        let at = self.written.iter().rposition(is)?;
        let written = self.written[at + 1..].to_vec();
        (!written.is_empty()).then_some(Stepped { written, ..self })
    }
}

/// The row whose text field is open.
#[derive(Clone, Debug, PartialEq)]
struct Editing {
    setting: Setting,
    /// The text the row showed when the field opened, which the field starts with.
    shown: String,
    /// Whether a click opened the field and no later click has pressed inside it, so a press
    /// may still belong to the double click that opened it.
    of_click: bool,
}

/// A scope without settings, which holds a place while a method takes a scope by value, and the
/// settings of a palette that lists none.
impl Default for SettingsScope {
    fn default() -> SettingsScope {
        SettingsScope {
            platform: Platform::current(),
            listed: &[],
            rows: Vec::new(),
            selected: 0,
            editing: None,
            refused: Vec::new(),
            stepped: None,
        }
    }
}

impl SettingsScope {
    /// Every row that applies on `platform`, with the first selected.
    pub(crate) fn new(platform: Platform) -> SettingsScope {
        SettingsScope {
            platform,
            listed: &Setting::ALL,
            ..SettingsScope::default()
        }
        .with_query("")
    }

    /// The scope with the settings whose label, key or explanation holds `query` in any case,
    /// then the row of the config file, which every query keeps. The first row is selected.
    #[must_use]
    pub(crate) fn with_query(self, query: &str) -> SettingsScope {
        let query = query.trim().to_lowercase();
        let rows = self
            .listed
            .iter()
            .copied()
            .filter(|setting| setting.applies_on(self.platform))
            .filter(|setting| {
                [setting.label(), setting.key(), setting.explanation()]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
            })
            .map(Row::Setting)
            .chain([Row::OpenConfig])
            .collect();
        SettingsScope {
            rows,
            selected: 0,
            ..self
        }
    }

    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    #[cfg(test)]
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

    /// The row whose text field is open, and the text that the field starts with.
    pub(crate) fn editing(&self) -> Option<(Setting, &str)> {
        self.editing
            .as_ref()
            .map(|editing| (editing.setting, editing.shown.as_str()))
    }

    /// The problem that the row of `setting` shows: why the scope didn't write the last text
    /// typed into it, or else `checked`, the config check's problem with its key.
    pub(crate) fn problem<'a>(
        &'a self,
        setting: Setting,
        checked: Option<&'a Arc<str>>,
    ) -> Option<&'a Arc<str>> {
        self.refused
            .iter()
            .find(|(refused, _)| *refused == setting)
            .map(|(_, problem)| problem)
            .or(checked)
    }

    /// The scope after the settings changed from `before` to `after`. A row whose value or whose
    /// problem from the config check changed no longer shows why its typed text was refused. A
    /// stepper steps from the file again once it shows the number written last or one that
    /// no step wrote.
    #[must_use]
    pub(crate) fn reloaded(self, before: &[Drawn], after: &[Drawn]) -> SettingsScope {
        let refused = self
            .refused
            .into_iter()
            .filter(|(setting, _)| {
                let of_row = |rows| drawn_of(rows, *setting);
                of_row(before) == of_row(after)
            })
            .collect();
        let stepped = self
            .stepped
            .and_then(|stepped| stepped.reloaded(before, after));
        SettingsScope {
            refused,
            stepped,
            ..self
        }
    }

    /// The scope after a write to the config file failed. The file keeps the number that the
    /// stepper stepped from, so the next step starts from the file again.
    #[must_use]
    pub(crate) fn write_failed(self) -> SettingsScope {
        SettingsScope {
            stepped: None,
            ..self
        }
    }

    /// The scope with `row` selected, as a click on it selects it.
    #[must_use]
    pub(crate) fn select(self, row: Row) -> SettingsScope {
        let selected = self
            .rows
            .iter()
            .position(|shown| *shown == row)
            .unwrap_or(self.selected);
        SettingsScope { selected, ..self }
    }
}

impl List for SettingsScope {
    type Choice = Row;

    fn select_next(self) -> Self {
        let selected = (self.selected + 1) % self.rows.len().max(1);
        SettingsScope { selected, ..self }
    }

    fn select_previous(self) -> Self {
        let count = self.rows.len().max(1);
        let selected = (self.selected + count - 1) % count;
        SettingsScope { selected, ..self }
    }

    fn chosen(&self) -> Option<Row> {
        Some(self.selected())
    }
}

#[cfg(test)]
mod tests;
