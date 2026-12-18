//! The value that each row of the scope Settings shows, and the problem next to it. This
//! module is in the pure core.

use std::sync::Arc;

use super::Setting;
use crate::config::{self, Config, Problem};
use crate::keys::OptionKey;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;
use crate::themes::{Appearance, ThemeMode};

/// What a row shows at its right, and the control that draws it (`docs/design.md`,
/// Settings). A text is in an `Arc`, which the scope draws on every frame without a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// An on or off value, drawn as a switch.
    Switch(bool),
    /// A value of a few, as the file writes them, and the current one, drawn as a switch of
    /// segments. Enter writes the next.
    Choice {
        options: Vec<&'static str>,
        current: usize,
    },
    /// A number, drawn as a stepper.
    Number(Arc<str>),
    /// A text, drawn in a box.
    Text(Arc<str>),
    /// The name of a theme, drawn with an arrow that opens the themes.
    Theme(Arc<str>),
}

/// The position of `mode` in `ThemeMode::ALL`, the order that Enter moves through.
pub(super) fn mode_index(mode: ThemeMode) -> usize {
    ThemeMode::ALL
        .iter()
        .position(|each| *each == mode)
        .unwrap_or_default()
}

/// The value of a row, and whether the file leaves its key out so its default applies, which
/// the scope draws dim.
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

    pub(crate) fn number(text: &str, is_default: bool) -> Value {
        Value {
            shown: Shown::Number(text.into()),
            is_default,
        }
    }

    pub(crate) fn theme(name: &str, is_default: bool) -> Value {
        Value {
            shown: Shown::Theme(name.into()),
            is_default,
        }
    }

    pub(crate) fn switch(on: bool, is_default: bool) -> Value {
        Value {
            shown: Shown::Switch(on),
            is_default,
        }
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
            Shown::Number(text) | Shown::Text(text) | Shown::Theme(text) => text,
            Shown::Choice { options, current } => options.get(*current).copied().unwrap_or(""),
            Shown::Switch(_) => "",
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
pub(super) fn value(setting: Setting, config: &Config, defaults: &Defaults) -> Value {
    let is_default = !config.sets(setting.key());
    match setting {
        Setting::FontFamily => {
            Value::text(config::font_family_name(&config.font_family), is_default)
        }
        Setting::FontSize => Value::number(&config.font_size.to_string(), is_default),
        Setting::ThemeMode => Value::choice(
            &ThemeMode::ALL.map(ThemeMode::name),
            mode_index(config.theme_mode),
            is_default,
        ),
        Setting::ThemeLight => Value::theme(config.theme_name(Appearance::Light), is_default),
        Setting::ThemeDark => Value::theme(config.theme_name(Appearance::Dark), is_default),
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
        Setting::ShellIntegration => {
            Value::switch(config.shell_integration == ShellIntegration::On, is_default)
        }
        Setting::NotifyAfterSeconds => {
            Value::number(&config.notify_after.as_secs().to_string(), is_default)
        }
    }
}

/// A setting's value and the config check's problem with its key, as the scope draws them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) setting: Setting,
    pub(crate) value: Value,
    pub(crate) problem: Option<Arc<str>>,
}

impl Drawn {
    /// Every setting with its value in `config` and its problem among `problems`.
    pub(crate) fn all(config: &Config, problems: &[Problem], defaults: &Defaults) -> Vec<Drawn> {
        Setting::ALL
            .into_iter()
            .map(|setting| Drawn {
                setting,
                value: value(setting, config, defaults),
                problem: problem(setting, problems).map(Arc::from),
            })
            .collect()
    }
}

/// The row of `setting` among `rows`.
pub(crate) fn drawn_of(rows: &[Drawn], setting: Setting) -> Option<&Drawn> {
    rows.iter().find(|row| row.setting == setting)
}

/// A shell's program and arguments apart by spaces, with a word that holds a space or is empty
/// in double quotes, as `words` reads it back.
fn shell_text(shell: &Shell) -> String {
    std::iter::once(&shell.program)
        .chain(&shell.args)
        .map(|word| {
            if word.is_empty() || word.contains(char::is_whitespace) {
                format!("\"{word}\"")
            } else {
                word.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text of the first problem of the config file that is about `setting`'s key, which the
/// scope shows under the row.
pub(crate) fn problem(setting: Setting, problems: &[Problem]) -> Option<&str> {
    problems
        .iter()
        .find(|problem| problem.key.as_deref() == Some(setting.key()))
        .map(|problem| problem.text.as_str())
}
