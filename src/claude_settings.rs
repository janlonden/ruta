//! What Claude Code's `settings.json` says about how Claude Code tells the user it waits for
//! them, and the texts that turn on its bell or add Ruta's Notification hook (`docs/design.md`,
//! Claude Code's bell). This module is in the pure core.

use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::Value;

use hook::Hook;

/// The key that picks how Claude Code tells the user it waits for them.
const KEY: &str = "preferredNotifChannel";

/// The value of `KEY` that leaves the choice to Claude Code, which picks nothing for Ruta.
const AUTO: &str = "auto";

/// The value of `KEY` that makes Claude Code ring the bell in any terminal.
const TERMINAL_BELL: &str = "terminal_bell";

/// The key that holds Claude Code's hooks, by event.
const HOOKS: &str = "hooks";

/// The event of the hooks that run when Claude Code sends a notification.
const NOTIFICATION: &str = "Notification";

/// What the settings file says about how Claude Code tells the user it waits for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The key is missing or `auto` and Ruta's hook isn't there, so Ruta makes its offer.
    Offer,
    /// The key has another value, which the user chose.
    Chosen,
    /// The file holds Ruta's Notification hook.
    Hooked,
    /// Ruta can't read the file, so it writes nothing.
    Problem(Problem),
}

/// Why Ruta can't read the settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// The text isn't JSON, with the parser's message.
    NotJson(String),
    /// The text is JSON, but not an object.
    NotObject,
    /// The value of `hooks` isn't an object.
    HooksNotObject,
    /// The value of `Notification` in `hooks` isn't an array.
    NotificationNotArray,
}

impl Problem {
    /// What the problems box says about the file.
    pub(crate) fn line(&self) -> String {
        match self {
            Problem::NotJson(message) => format!("It isn't valid JSON: {message}"),
            Problem::NotObject => "It isn't a JSON object.".to_string(),
            Problem::HooksNotObject => format!("Its \"{HOOKS}\" isn't a JSON object."),
            Problem::NotificationNotArray => {
                format!("Its \"{NOTIFICATION}\" in \"{HOOKS}\" isn't a JSON array.")
            }
        }
    }
}

/// Where Ruta's hook goes in the settings file's object.
enum Place<'a> {
    /// The object has no `hooks`.
    NoHooks,
    /// The `hooks` object, which has no `Notification`.
    NoNotification(&'a serde_json::Map<String, Value>),
    /// The `Notification` array in `hooks`.
    Notification(&'a [Value]),
}

/// Where Ruta's hook goes in `object`, the settings file's object, or why it can't go there.
fn place(object: &serde_json::Map<String, Value>) -> Result<Place<'_>, Problem> {
    let Some(hooks) = object.get(HOOKS) else {
        return Ok(Place::NoHooks);
    };
    let Value::Object(hooks) = hooks else {
        return Err(Problem::HooksNotObject);
    };
    match hooks.get(NOTIFICATION) {
        None => Ok(Place::NoNotification(hooks)),
        Some(Value::Array(notification)) => Ok(Place::Notification(notification)),
        Some(_) => Err(Problem::NotificationNotArray),
    }
}

/// The variable of Ruta's environment that names Claude Code's config folder.
pub(crate) const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// Claude Code's config folder: `config_dir`, the value of `CONFIG_DIR`, or `.claude` in the
/// `home` folder when the variable is unset or empty.
pub(crate) fn config_folder(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    config_dir
        .filter(|folder| !folder.is_empty())
        .map_or_else(|| home.join(".claude"), PathBuf::from)
}

/// Claude Code's user settings file: `settings.json` in its config folder.
pub(crate) fn settings_path(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    config_folder(config_dir, home).join("settings.json")
}

/// What the settings file `text` says about how Claude Code tells the user it waits for them.
/// `None` is a missing file. Ruta's hook counts before the key, and the key before a `hooks`
/// that Ruta can't add to, which matters only for a file that Ruta would change.
pub(crate) fn read(text: Option<&str>) -> Reading {
    let object = match settings(text) {
        Ok(object) => object,
        Err(problem) => return Reading::Problem(problem),
    };
    let place = place(&object);
    if let Ok(Place::Notification(notification)) = place
        && Hook::OF_THIS_PLATFORM.is_in(notification)
    {
        return Reading::Hooked;
    }
    if object
        .get(KEY)
        .is_some_and(|value| value.as_str() != Some(AUTO))
    {
        return Reading::Chosen;
    }
    match place {
        Ok(_) => Reading::Offer,
        Err(problem) => Reading::Problem(problem),
    }
}

/// The settings file `text` with Ruta's Notification hook added, or `None` when `read` says it
/// is no offer. `None` for `text` is a missing file. The hook goes first in `hooks`,
/// `Notification` or the object, after the opening bracket, so the rest of the text stays as
/// it was.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the palette's command writes the bell until it writes the hook"
    )
)]
#[must_use]
pub(crate) fn hooked(text: Option<&str>) -> Option<String> {
    let entry = Hook::OF_THIS_PLATFORM.entry();
    let Some(text) = text else {
        return Some(format!(
            "{{\n  \"{HOOKS}\": {{\n    \"{NOTIFICATION}\": [{entry}]\n  }}\n}}\n"
        ));
    };
    if read(Some(text)) != Reading::Offer {
        return None;
    }
    let object = settings(Some(text)).ok()?;
    // A valid JSON object starts with its brace, after any whitespace.
    let brace = text.find('{')?;
    let (bracket, new, is_empty) = match place(&object).ok()? {
        Place::NoHooks => (
            brace,
            format!("\"{HOOKS}\": {{\"{NOTIFICATION}\": [{entry}]}}"),
            object.is_empty(),
        ),
        Place::NoNotification(hooks) => (
            member(text, brace, HOOKS)?,
            format!("\"{NOTIFICATION}\": [{entry}]"),
            hooks.is_empty(),
        ),
        Place::Notification(notification) => (
            member(text, member(text, brace, HOOKS)?, NOTIFICATION)?,
            entry,
            notification.is_empty(),
        ),
    };
    let comma = if is_empty { "" } else { "," };
    let (before, after) = text.split_at(bracket + 1);
    Some(format!("{before}{new}{comma}{after}"))
}

/// The settings file `text` with the bell turned on, or `None` when `read` says it is no
/// offer. `None` for `text` is a missing file.
#[must_use]
pub(crate) fn turned_on(text: Option<&str>) -> Option<String> {
    let pair = format!("\"{KEY}\": \"{TERMINAL_BELL}\"");
    let Some(text) = text else {
        return Some(format!("{{ {pair} }}\n"));
    };
    if read(Some(text)) != Reading::Offer {
        return None;
    }
    let object = settings(Some(text)).ok()?;
    let (start, end, new) = match object.get(KEY) {
        None => {
            // A valid JSON object starts with its brace, after any whitespace.
            let brace = text.find('{')? + 1;
            let comma = if object.is_empty() { "" } else { "," };
            (brace, brace, format!("{pair}{comma}"))
        }
        Some(Value::String(value)) if value == AUTO => {
            let value = top_level_value(text)?;
            (value.start, value.end, format!("\"{TERMINAL_BELL}\""))
        }
        Some(_) => return None,
    };
    Some(format!("{}{new}{}", &text[..start], &text[end..]))
}

/// The bytes of the string that is the value of the last top-level `KEY` in `text`, a valid
/// JSON object.
fn top_level_value(text: &str) -> Option<Range<usize>> {
    let value = member(text, text.find('{')?, KEY)?;
    Some(value..string_end(text.as_bytes(), value))
}

/// The index of the first byte of the value of the last member `key` of the object whose
/// opening brace is at `brace` in `text`, valid JSON. Claude Code reads the last of two equal
/// keys, as `serde_json` does.
fn member(text: &str, brace: usize, key: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    // The depth inside the object's own members, which are at depth 0.
    let mut depth = 0_usize;
    let mut index = brace + 1;
    let mut found = None;
    while index < bytes.len() {
        match bytes[index] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth == 0 => return found,
            b'}' | b']' => depth -= 1,
            b'"' => {
                let end = string_end(bytes, index);
                let colon = skip_whitespace(bytes, end);
                if depth == 0
                    && bytes.get(colon) == Some(&b':')
                    && serde_json::from_str::<String>(&text[index..end])
                        .is_ok_and(|name| name == key)
                {
                    found = Some(skip_whitespace(bytes, colon + 1));
                }
                index = end;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    found
}

/// The index after the string that starts with the quote at `start`.
fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

/// The index of the first byte from `start` on that isn't JSON whitespace.
fn skip_whitespace(bytes: &[u8], start: usize) -> usize {
    bytes[start.min(bytes.len())..]
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .map_or(bytes.len(), |offset| start + offset)
}

/// The top-level object of the settings file `text`, which is empty for a missing file.
fn settings(text: Option<&str>) -> Result<serde_json::Map<String, Value>, Problem> {
    let Some(text) = text else {
        return Ok(serde_json::Map::new());
    };
    match serde_json::from_str(text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(Problem::NotObject),
        Err(error) => Err(Problem::NotJson(error.to_string())),
    }
}

pub(crate) mod file;
pub(crate) mod hook;

#[cfg(test)]
mod tests;
