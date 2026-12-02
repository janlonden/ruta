//! Shell integration (ADR 0005): the folders that a shell's prompt prints in OSC 7 and OSC
//! 9;9 sequences. This module is in the pure core.

use std::path::PathBuf;

use crate::shell_quoting::Quoting;

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
/// The longest OSC sequence the scanner keeps. A percent-encoded path of `PATH_MAX` (4096
/// bytes on Linux) fits, and a longer sequence reports no folder.
const LONGEST_SEQUENCE: usize = 16 * 1024;

/// What Ruta adds to a shell to start it with shell integration (ADR 0005).
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "macOS and Linux shells get no shell integration (ADR 0005)"
    )
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Integration {
    /// Arguments after the shell's own.
    Arguments(Vec<String>),
    /// The value of cmd's `PROMPT` variable.
    Prompt(String),
    /// The shell gets no integration.
    None,
}

#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "macOS and Linux shells get no shell integration (ADR 0005)"
    )
)]
impl Integration {
    /// The script that PowerShell runs after the profile, with `-NoExit` so that it stays open.
    /// It wraps the prompt function so that each prompt prints its folder in OSC 9;9 first. A
    /// provider path that isn't a folder, such as `HKCU:\`, prints nothing. The original prompt
    /// runs first, because prompt tools read `$?` for the last command's result. The script has
    /// no double quotes, so the quoting of its argument can't break it.
    const POWERSHELL_SCRIPT: &str = "$global:RutaPrompt = $function:prompt; \
         function global:prompt { \
         $prompt = & $global:RutaPrompt; \
         $location = $executionContext.SessionState.Path.CurrentLocation; \
         if ($location.Provider.Name -ne 'FileSystem') { return $prompt }; \
         ('{0}]9;9;{1}{2}{1}{0}\\' -f [char]27, [char]34, $location.ProviderPath) + $prompt }";

    /// The prompt that cmd shows when the `PROMPT` variable is unset.
    const CMD_DEFAULT_PROMPT: &str = "$P$G";

    /// The integration of the shell that `program` starts with `arguments`, picked from the
    /// program's file name as its quoting is. `user_prompt` is the `PROMPT` variable that cmd
    /// would otherwise get. PowerShell whose arguments run a command or a file of the user's
    /// gets none, because those parameters take the rest of the command line.
    pub(crate) fn for_shell(
        program: &str,
        arguments: &[String],
        user_prompt: Option<&str>,
    ) -> Integration {
        match Quoting::of_program(program) {
            Quoting::PowerShell if arguments.iter().any(|argument| runs_users_own(argument)) => {
                Integration::None
            }
            Quoting::PowerShell => Integration::Arguments(vec![
                "-NoExit".into(),
                "-Command".into(),
                Integration::POWERSHELL_SCRIPT.into(),
            ]),
            Quoting::Cmd => {
                let user_prompt = user_prompt
                    .filter(|prompt| !prompt.is_empty())
                    .unwrap_or(Integration::CMD_DEFAULT_PROMPT);
                Integration::Prompt(format!("$e]9;9;$P$e\\{user_prompt}"))
            }
            Quoting::Posix => Integration::None,
        }
    }
}

/// PowerShell's parameters that take the rest of the command line, each with the shortest
/// prefix that PowerShell reads as it. PowerShell reads any longer prefix of the name too.
const RUNS_USERS_OWN: [(&str, &str); 6] = [
    ("command", "c"),
    ("commandwithargs", "commandwithargs"),
    ("cwa", "cwa"),
    ("encodedcommand", "e"),
    ("ec", "ec"),
    ("file", "f"),
];

/// Whether `argument` is one of `RUNS_USERS_OWN`, in any case, as PowerShell reads it.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "macOS and Linux shells get no shell integration (ADR 0005)"
    )
)]
fn runs_users_own(argument: &str) -> bool {
    let Some(name) = parameter_name(argument) else {
        return false;
    };
    RUNS_USERS_OWN.iter().any(|(parameter, shortest)| {
        name.len() >= shortest.len()
            && parameter
                .get(..name.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(name))
    })
}

/// The name of a PowerShell parameter without the `-`, `--` or `/` in front, or `None` when
/// `argument` is no parameter. PowerShell takes the en, em and horizontal bar dashes for `-`.
fn parameter_name(argument: &str) -> Option<&str> {
    let is_dash = |character: char| matches!(character, '-' | '\u{2013}' | '\u{2014}' | '\u{2015}');
    let name = argument.strip_prefix(|character: char| is_dash(character) || character == '/')?;
    Some(name.strip_prefix(is_dash).unwrap_or(name))
}

/// Finds the folders that shell integration prints in a terminal's output, which arrives in
/// reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FolderScanner {
    state: State,
    /// The bytes of the OSC sequence so far, between `ESC ]` and its end.
    sequence: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Text,
    /// After an `ESC` in text.
    Escape,
    /// Inside an OSC sequence.
    Sequence,
    /// After an `ESC` inside an OSC sequence, which `\` makes the sequence's end.
    SequenceEscape,
}

impl FolderScanner {
    /// The last folder that `output` reports, or `None` when it reports none.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<PathBuf> {
        output
            .iter()
            .fold(None, |last, &byte| self.step(byte).or(last))
    }

    fn step(&mut self, byte: u8) -> Option<PathBuf> {
        let (state, folder) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape, b'\\') => {
                (State::Text, folder(&self.sequence))
            }
            (State::Sequence, ESCAPE) => (State::SequenceEscape, None),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => (State::Text, None),
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, None)
            }
            (State::Escape | State::SequenceEscape, b']') => {
                self.sequence.clear();
                (State::Sequence, None)
            }
            (State::Text | State::Escape | State::SequenceEscape, ESCAPE) => (State::Escape, None),
            (State::Text | State::Escape | State::SequenceEscape, _) => (State::Text, None),
        };
        self.state = state;
        folder
    }
}

/// The folder of a complete OSC sequence, without its `ESC ]` and its end.
fn folder(sequence: &[u8]) -> Option<PathBuf> {
    let path = match sequence {
        [b'7', b';', url @ ..] => file_url_path(url)?,
        [b'9', b';', b'9', b';', path @ ..] => windows_path(path)?,
        _ => return None,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The percent-decoded path of a `file://host/path` URL. A Windows path comes as
/// `/C:/Users`, and the drive goes first.
fn file_url_path(url: &[u8]) -> Option<String> {
    let after_scheme = url.strip_prefix(b"file://")?;
    let path_start = after_scheme.iter().position(|&byte| byte == b'/')?;
    let path = &after_scheme[path_start..];
    let path = match path {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
        _ => path,
    };
    String::from_utf8(percent_decoded(path)).ok()
}

/// The path of an OSC 9;9 sequence, which Windows Terminal's documentation writes in quotes.
fn windows_path(path: &[u8]) -> Option<String> {
    let unquoted = path
        .strip_prefix(b"\"")
        .and_then(|path| path.strip_suffix(b"\""))
        .unwrap_or(path);
    String::from_utf8(unquoted.to_vec()).ok()
}

/// `text` with each `%` and two hex digits replaced by the byte they name. A `%` without two
/// hex digits after it stays as it is.
fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [first, after @ ..] = rest {
        let escaped = match (first, after) {
            (b'%', [high, low, ..]) => hex_value(*high).zip(hex_value(*low)),
            _ => None,
        };
        let (byte, next) = escaped.map_or((*first, after), |(high, low)| {
            (high * 16 + low, &after[2..])
        });
        decoded.push(byte);
        rest = next;
    }
    decoded
}

fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).map(|value| value as u8)
}

#[cfg(test)]
mod tests;
