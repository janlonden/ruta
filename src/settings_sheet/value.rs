//! The value that each row of the settings sheet shows, and the problem next to it. This
//! module is in the pure core.

use std::sync::Arc;

use super::Setting;
use crate::config::{self, Config};
use crate::keys::OptionKey;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;
use crate::themes::{Appearance, ThemeMode};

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
pub(super) fn mode_index(mode: ThemeMode) -> usize {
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
        Setting::ShellIntegration => {
            Value::switch(config.shell_integration == ShellIntegration::On, is_default)
        }
        Setting::NotifyAfterSeconds => {
            Value::text(&config.notify_after.as_secs().to_string(), is_default)
        }
    }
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
