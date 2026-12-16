//! What Enter on a row of the settings sheet and the text typed into a row's field ask of the
//! sheet. This module is in the pure core.

use super::{Row, Setting, Written, mode_index};
use crate::config::Config;
use crate::keys::OptionKey;
use crate::shell_integration::ShellIntegration;
use crate::themes::{Appearance, ThemeMode};

/// What the sheet's view carries out after a key, a click or the keyboard leaving a field.
/// Enter on a row asks one of `Write`, `Edit`, `ChooseTheme` and `OpenConfig`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// Nothing but drawing the sheet again: the selection moved, or a field closed.
    Redraw,
    Write(Setting, Written),
    /// A text field takes the row's place, with the row's value.
    Edit(Setting),
    /// "Choose theme" opens on the list of the appearance.
    ChooseTheme(Appearance),
    OpenConfig,
    /// The sheet closes.
    Dismiss,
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
        Setting::ShellIntegration => {
            Written::Bool(config.shell_integration == ShellIntegration::Off)
        }
        Setting::ThemeLight => return Step::ChooseTheme(Appearance::Light),
        Setting::ThemeDark => return Step::ChooseTheme(Appearance::Dark),
        Setting::FontFamily
        | Setting::FontSize
        | Setting::Shell
        | Setting::Editor
        | Setting::NotifyAfterSeconds => {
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
    // The field starts with the shown text, so a value with a space at an end comes back whole
    // when Enter confirms it unchanged.
    let trimmed = typed.trim();
    if typed == shown || trimmed == shown {
        return Commit::Unchanged;
    }
    let typed = trimmed;
    match setting {
        Setting::FontSize => font_size(typed),
        Setting::NotifyAfterSeconds => whole_seconds(typed),
        Setting::Shell => Commit::Write(Written::Words(words(typed))),
        Setting::FontFamily | Setting::Editor => Commit::Write(Written::Text(typed.into())),
        Setting::ThemeMode
        | Setting::ThemeLight
        | Setting::ThemeDark
        | Setting::OptionAsMeta
        | Setting::ShellIntegration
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
        (Err(_), Ok(size)) if size.is_finite() => {
            Commit::Write(whole(size).map_or(Written::Float(size), Written::Integer))
        }
        (Err(_), _) => Commit::Refused(format!("{key} must be a number, not {typed}")),
    }
}

/// `number` as an integer when it is whole and an `i64` holds it, as for `14.0` or `1.4e1`.
fn whole(number: f64) -> Option<i64> {
    let integer = number as i64;
    (integer as f64)
        .total_cmp(&number)
        .is_eq()
        .then_some(integer)
}

/// A whole number of seconds as an integer. The config check judges its range after the
/// reload, as it judges an edit by hand.
fn whole_seconds(typed: &str) -> Commit {
    typed.parse::<i64>().map_or_else(
        |_| {
            Commit::Refused(format!(
                "{} must be a whole number, not {typed}",
                Setting::NotifyAfterSeconds.key()
            ))
        },
        |seconds| Commit::Write(Written::Integer(seconds)),
    )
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
