//! What Enter on a row of the scope Settings and the text typed into a row's field ask of the
//! scope. This module is in the pure core.

use super::{Row, Setting, Written, mode_index};
use crate::config::{self, Config};
use crate::font_size;
use crate::keys::OptionKey;
use crate::shell_integration::ShellIntegration;
use crate::themes::{Appearance, ThemeMode};

/// What the scope's view carries out after a key, a click or the keyboard leaving a field.
/// Enter on a row asks one of `Write`, `Edit`, `ChooseTheme` and `OpenConfig`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// Nothing but drawing the scope again: the selection moved, or a field closed.
    Redraw,
    Write(Setting, Written),
    /// A text field takes the row's place, with the row's value.
    Edit(Setting),
    /// "Choose theme" opens on the list of the appearance.
    ChooseTheme(Appearance),
    OpenConfig,
    /// The Command palette closes.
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

/// A part of a row's control that a click acts on by itself (`docs/design.md`, Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The segment at this position of a switch of segments.
    Choice(usize),
    /// The stepper's minus.
    Minus,
    /// The stepper's plus.
    Plus,
}

/// What a click on `part` of the control of `setting` does with the values in `config`: a
/// segment writes its choice, and minus or plus write the number 1 less or 1 more than `from`,
/// or than the number in `config` without it. A click on the current segment, or a step out of
/// the range that the config check takes, writes nothing.
pub(crate) fn act_on(setting: Setting, part: Part, config: &Config, from: Option<f64>) -> Step {
    let written = match (setting, part) {
        (Setting::ThemeMode, Part::Choice(index)) => ThemeMode::ALL
            .get(index)
            .filter(|mode| **mode != config.theme_mode)
            .map(|mode| Written::Text(mode.name().into())),
        (Setting::FontSize, Part::Minus | Part::Plus) => {
            let size = from.map_or(config.font_size, |size| size as f32);
            let size = as_written(size + by(part) as f32);
            is_steppable(setting, size)
                .then(|| whole(size).map_or(Written::Float(size), Written::Integer))
        }
        (Setting::NotifyAfterSeconds, Part::Minus | Part::Plus) => {
            let seconds = from.unwrap_or(config.notify_after.as_secs() as f64) + by(part);
            is_steppable(setting, seconds).then_some(Written::Integer(seconds as i64))
        }
        (Setting::ThemeMode, Part::Minus | Part::Plus)
        | (Setting::FontSize | Setting::NotifyAfterSeconds, Part::Choice(_))
        | (
            Setting::FontFamily
            | Setting::ThemeLight
            | Setting::ThemeDark
            | Setting::Shell
            | Setting::ShellIntegration
            | Setting::OptionAsMeta
            | Setting::Editor
            | Setting::CheckForUpdates,
            Part::Choice(_) | Part::Minus | Part::Plus,
        ) => None,
    };
    written.map_or(Step::Redraw, |written| Step::Write(setting, written))
}

/// Whether `number` is in the range that the config check takes for `setting`, where its
/// stepper steps.
pub(super) fn is_steppable(setting: Setting, number: f64) -> bool {
    match setting {
        Setting::FontSize => {
            (f64::from(font_size::MIN)..=f64::from(font_size::MAX)).contains(&number)
        }
        Setting::NotifyAfterSeconds => {
            (0.0..=config::NOTIFY_AFTER_MAX_SECONDS as f64).contains(&number)
        }
        Setting::FontFamily
        | Setting::ThemeMode
        | Setting::ThemeLight
        | Setting::ThemeDark
        | Setting::Shell
        | Setting::ShellIntegration
        | Setting::OptionAsMeta
        | Setting::Editor
        | Setting::CheckForUpdates => false,
    }
}

/// `size` as the shortest decimal that reads back as it, so a size of `12.1` plus 1 writes
/// `13.1` and not the digits that widening the `f32` adds.
fn as_written(size: f32) -> f64 {
    size.to_string().parse().unwrap_or_else(|_| f64::from(size))
}

/// What a step of the stepper adds to its number.
fn by(part: Part) -> f64 {
    match part {
        Part::Minus => -1.,
        Part::Plus => 1.,
        Part::Choice(_) => 0.,
    }
}

/// What the text typed into the field of `setting` asks of the scope.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Commit {
    /// The text is the value the row showed, so the file stays as it is.
    Unchanged,
    Write(Written),
    /// The scope can't write the text as the key's type, and says why next to the field.
    Refused(String),
}

/// What `typed` asks of the scope when the field of `setting`, which started with `shown`,
/// closes. A text is written as typed, and the config check judges it after the reload, as it
/// judges an edit by hand. Only a font size that is no number is refused here, because the
/// scope writes a font size as a number (`docs/design.md`, Settings).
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
