//! What Claude Code's `settings.json` says about its bell, and the text that turns the bell on
//! (`docs/design.md`, Claude Code's bell). This module is in the pure core.

use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The name of the palette's command that turns on the bell.
pub(crate) const LABEL: &str = "Turn on Claude Code's bell";

/// The question that the command asks before it writes the file.
pub(crate) const QUESTION: &str =
    "Claude Code doesn't tell Ruta when it waits for you. Turn on its terminal bell?";

/// The detail under `QUESTION`.
pub(crate) const DETAIL: &str =
    "Claude Code then rings the bell in every terminal, not only in Ruta.";

/// The answers to `QUESTION`. The first one writes the file.
pub(crate) const ANSWERS: [&str; 2] = ["Turn on", "Not now"];

/// The key that picks how Claude Code tells the user it waits for them.
const KEY: &str = "preferredNotifChannel";

/// The value of `KEY` that leaves the choice to Claude Code, which picks nothing for Ruta.
const AUTO: &str = "auto";

/// The value of `KEY` that makes Claude Code ring the bell in any terminal.
const TERMINAL_BELL: &str = "terminal_bell";

/// What the settings file says about the bell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The key is missing or `auto`, so Ruta offers to turn the bell on.
    Offer,
    /// The key has another value, which the user chose.
    Chosen,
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
}

impl Problem {
    /// What the problems box says under `problem_heading`.
    pub(crate) fn line(&self) -> String {
        match self {
            Problem::NotJson(message) => format!("It isn't valid JSON: {message}"),
            Problem::NotObject => "It isn't a JSON object.".to_string(),
        }
    }
}

/// The heading in the problems box when Ruta couldn't turn the bell on in the file at `path`.
pub(crate) fn problem_heading(path: &Path) -> String {
    format!(
        "Ruta didn't turn on Claude Code's bell in {}:",
        path.display()
    )
}

/// Claude Code's user settings file: `settings.json` in `config_dir`, the value of
/// `CLAUDE_CONFIG_DIR`, or in `.claude` in the `home` folder when the variable is unset or
/// empty.
pub(crate) fn settings_path(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    config_dir
        .filter(|folder| !folder.is_empty())
        .map_or_else(|| home.join(".claude"), PathBuf::from)
        .join("settings.json")
}

/// Whether a terminal's command in the foreground, with the name `command` and the program
/// file `program`, is Claude Code. Its installer links `claude` to a file named after the
/// version in `claude/versions`, and macOS names the process after that file
/// (`docs/facts.md`, Claude Code in Ruta and in tests).
pub(crate) fn is_claude_code(command: &str, program: Option<&Path>) -> bool {
    command == "claude"
        || program
            .and_then(Path::parent)
            .is_some_and(|folder| folder.ends_with("claude/versions"))
}

/// What the settings file `text` says about the bell. `None` is a missing file.
pub(crate) fn read(text: Option<&str>) -> Reading {
    let object = match settings(text) {
        Ok(object) => object,
        Err(problem) => return Reading::Problem(problem),
    };
    match object.get(KEY) {
        None => Reading::Offer,
        Some(Value::String(value)) if value == AUTO => Reading::Offer,
        Some(_) => Reading::Chosen,
    }
}

/// The settings file `text` with the bell turned on, or `None` when `read` says it is no
/// offer. `None` for `text` is a missing file.
#[must_use]
pub(crate) fn turned_on(text: Option<&str>) -> Option<String> {
    let pair = format!("\"{KEY}\": \"{TERMINAL_BELL}\"");
    let Some(text) = text else {
        return Some(format!("{{ {pair} }}\n"));
    };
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
/// JSON object. Claude Code reads the last of two equal keys, as `serde_json` does.
fn top_level_value(text: &str) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    let mut index = 0;
    let mut found = None;
    while index < bytes.len() {
        match bytes[index] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let end = string_end(bytes, index);
                let colon = skip_whitespace(bytes, end);
                let is_our_key = depth == 1
                    && bytes.get(colon) == Some(&b':')
                    && serde_json::from_str::<String>(&text[index..end])
                        .is_ok_and(|key| key == KEY);
                index = end;
                if is_our_key {
                    let value = skip_whitespace(bytes, colon + 1);
                    index = string_end(bytes, value);
                    found = Some(value..index);
                }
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

#[cfg(test)]
mod tests;
