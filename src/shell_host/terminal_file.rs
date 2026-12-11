//! The file of a terminal that the shell host writes to disk, so that a launch after a logout
//! or a reboot can show the text again (`docs/adr/0010-terminal-text-is-saved-for-a-restart.md`):
//! when it is due for a write, its name, its format, what a restored terminal shows of it and
//! which files a launch leaves over. This module is in the pure core.

use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use super::protocol::{HostId, STATE_PART, ShellId};
use crate::claude_session::SessionId;

/// How long a terminal's output must stop before the shell host of the app writes its file, so
/// that a power loss loses at most the last 5 seconds of a busy terminal (`docs/design.md`,
/// Windows and quitting).
pub(crate) const QUIET: Duration = Duration::from_secs(5);

/// The most bytes of saved text that a new terminal shows, so that `ToHost::Open` with the text
/// fits in a frame.
const RESTORED_TEXT: usize = STATE_PART;

/// The names of the months in the dim line of a restored terminal.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// When the shell host checks which terminals are due for a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Occasion {
    /// A moment of the clock.
    At(Instant),
    /// The signal of a logout or a shutdown.
    SessionEnds,
}

/// Whether a terminal is due for a write, once its output has stopped for `quiet`.
/// `last_output` is when the last output that its file lacks arrived, or `None` when the file
/// has all of it. At the signal of a logout or a shutdown every terminal is due, so that each
/// has a file when the system ends its shell, even one whose file has gone since its last
/// write.
#[must_use]
pub(crate) fn is_due(last_output: Option<Instant>, occasion: Occasion, quiet: Duration) -> bool {
    match occasion {
        Occasion::At(now) => last_output.is_some_and(|last_output| now >= last_output + quiet),
        Occasion::SessionEnds => true,
    }
}

/// When the first of the terminals whose files lack the output that arrived at `last_outputs`
/// is due for a write, once its output has stopped for `quiet`.
#[must_use]
pub(crate) fn next_due(
    last_outputs: impl IntoIterator<Item = Option<Instant>>,
    quiet: Duration,
) -> Option<Instant> {
    last_outputs
        .into_iter()
        .flatten()
        .min()
        .map(|oldest| oldest + quiet)
}

/// The name of the file of the shell `shell` of the shell host `host` in the folder
/// `terminals`. Every shell host of a user writes to that folder, one for each program path,
/// so the name holds the shell host's number, which the saved windows record with the shell.
#[must_use]
pub(crate) fn file_name(host: HostId, shell: ShellId) -> String {
    format!("{}{}", host_prefix(host), shell.0)
}

/// The extension of the temporary file that a write renames over a terminal's file.
pub(crate) const PARTIAL: &str = "partial";

/// Whether the file or temporary file `name` in the folder `terminals` is left over once a
/// launch has restored its windows on the shell host `host`: a file that the saved windows
/// that the launch read don't name in `named`, and that isn't of `host`, whose every shell the
/// launch shows. The file of a shell of another shell host that still runs, such as that of
/// another build, stays while the saved windows name it (`docs/design.md`, Windows and
/// quitting).
#[must_use]
pub(crate) fn is_left_over(name: &str, named: &[String], host: HostId) -> bool {
    let file = name
        .rsplit_once('.')
        .filter(|(_, extension)| *extension == PARTIAL)
        .map_or(name, |(file, _)| file);
    !file.starts_with(&host_prefix(host)) && !named.iter().any(|named| named == file)
}

/// The start of the name of each file of `host`.
fn host_prefix(host: HostId) -> String {
    format!("{:016x}-", host.0)
}

/// What the file of a terminal holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TerminalFile {
    /// When the shell host wrote it, to the second.
    pub(crate) saved: SystemTime,
    /// The terminal's scrollback and screen, as `Screens::text` gives them.
    pub(crate) text: Vec<u8>,
    /// The id of the Claude Code session that ran in the terminal, which a launch after a
    /// restart resumes in its new shell.
    pub(crate) claude_session: Option<SessionId>,
}

/// The first line of a file: JSON, so that a field can be added that an older Ruta ignores.
#[derive(Serialize, Deserialize)]
struct Header {
    /// `TerminalFile::saved` in seconds since the Unix epoch.
    saved: u64,
    /// `TerminalFile::claude_session`, which a file of a Ruta before it lacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    claude_session: Option<String>,
}

impl TerminalFile {
    /// The bytes of the file: the header on its first line, and the text after it.
    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let header = serde_json::to_vec(&Header {
            saved: self.saved_seconds(),
            claude_session: self
                .claude_session
                .as_ref()
                .map(|id| id.as_str().to_owned()),
        })
        .expect("a struct of a number and a string is always written as JSON");
        let mut bytes = Vec::with_capacity(header.len() + 1 + self.text.len());
        bytes.extend(header);
        bytes.push(b'\n');
        bytes.extend_from_slice(&self.text);
        bytes
    }

    /// When the shell host wrote the file, in seconds since the Unix epoch, or 0 for a clock
    /// set before it.
    #[must_use]
    pub(crate) fn saved_seconds(&self) -> u64 {
        self.saved
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    /// What a terminal shows above its new shell after a restart, as `above_new_shell` gives
    /// it: the saved text, then a dim line that says when the shell host saved it, in the local
    /// time that `utc_offset` gives in seconds east of UTC.
    #[must_use]
    pub(crate) fn restored_text(&self, utc_offset: i64) -> Vec<u8> {
        above_new_shell(&self.text, &restored_line(self.saved_seconds(), utc_offset))
    }

    /// The file that `bytes` hold, or `None` when they don't start with a header or the header's
    /// time is past the range of the system's clock. A Claude Code session whose id
    /// `SessionId::new` doesn't take resumes nothing, because a launch types the id into a shell.
    #[must_use]
    pub(crate) fn decode(bytes: &[u8]) -> Option<TerminalFile> {
        let end = bytes.iter().position(|&byte| byte == b'\n')?;
        let header: Header = serde_json::from_slice(&bytes[..end]).ok()?;
        Some(TerminalFile {
            saved: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(header.saved))?,
            text: bytes[end + 1..].to_vec(),
            claude_session: header.claude_session.and_then(|id| SessionId::new(&id)),
        })
    }
}

/// What a terminal shows above its new shell: `text` and then `line`, a dim line that
/// `dim_line` made, as after a restart and after "Reopen closed terminal" (`docs/design.md`,
/// Windows and quitting). The new shell's prompt starts on the line below. A text longer than
/// `RESTORED_TEXT` keeps its end, from the start of a line, so that it fits a frame.
#[must_use]
pub(crate) fn above_new_shell(text: &[u8], line: &str) -> Vec<u8> {
    let text = last_part(text);
    let mut bytes = Vec::with_capacity(text.len() + 2 + line.len());
    if !text.is_empty() {
        bytes.extend_from_slice(text);
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes
}

/// `words` as the dim line under a terminal's old text, and the line break after it. Bright
/// black is the dim gray of both themes, where the faint style darkens the text of the light
/// theme.
#[must_use]
pub(crate) fn dim_line(words: &str) -> String {
    format!("\x1b[90m{words}\x1b[0m\r\n")
}

/// The day after 1970-01-01 and the minute of that day of the moment `seconds` after the Unix
/// epoch, in the local time that `utc_offset` gives in seconds east of UTC.
#[must_use]
pub(crate) fn local_day_and_minute(seconds: u64, utc_offset: i64) -> (i64, i64) {
    // A damaged terminal file can hold a time near the end of the clock's range, and its dim
    // line must not overflow.
    let seconds = i64::try_from(seconds)
        .unwrap_or(i64::MAX)
        .saturating_add(utc_offset);
    (seconds.div_euclid(86_400), seconds.rem_euclid(86_400) / 60)
}

/// The end of `text` from the start of the first line that leaves at most `RESTORED_TEXT`
/// bytes, or all of it when it is no longer.
fn last_part(text: &[u8]) -> &[u8] {
    if text.len() <= RESTORED_TEXT {
        return text;
    }
    let from = text.len() - RESTORED_TEXT;
    text[from..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(&[], |at| &text[from + at + 1..])
}

/// The dim line under the saved text, such as "Restored from 4 Dec 17:42", for a save at
/// `saved` seconds since the Unix epoch, and the line break after it.
fn restored_line(saved: u64, utc_offset: i64) -> String {
    let (day, minute) = local_day_and_minute(saved, utc_offset);
    let (month, day_of_month) = month_and_day(day);
    dim_line(&format!(
        "Restored from {day_of_month} {} {:02}:{:02}",
        MONTHS[month - 1],
        minute / 60,
        minute % 60
    ))
}

/// The month, from 1 to 12, and the day of the month of the day `day` after 1970-01-01, by
/// Howard Hinnant's `civil_from_days` (<https://howardhinnant.github.io/date_algorithms.html>).
fn month_and_day(day: i64) -> (usize, i64) {
    let shifted = day + 719_468;
    let day_of_era = shifted - shifted.div_euclid(146_097) * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    (month as usize, day_of_month)
}

#[cfg(test)]
mod tests;
