//! Paths quoted for the shell that runs in a terminal, as a drop of files on a terminal and
//! "Open in editor" type them. This module is in the pure core.

use std::path::{Path, PathBuf};

use crate::shell_program::ShellKind;

/// `path` as a shell of `kind` reads it. A POSIX shell gets it byte for byte. PowerShell and
/// cmd run on Windows, whose file names are UTF-16, so a name that isn't Unicode loses the
/// characters that aren't.
pub(crate) fn quoted_path(path: &Path, kind: ShellKind) -> String {
    match kind {
        ShellKind::Posix => posix_quoted(path.as_os_str().as_encoded_bytes()),
        ShellKind::Fish => fish_quoted(path.as_os_str().as_encoded_bytes()),
        ShellKind::PowerShell => powershell_quoted(&path.to_string_lossy()),
        ShellKind::Cmd => cmd_quoted(&path.to_string_lossy()),
    }
}

/// The text that a drop of `paths` on a terminal types, quoted for its shell, which
/// `keys::paste` then sends (`docs/design.md`, Mouse), or `None` for a drop of no paths. A
/// space follows the last path, as in Terminal.app and iTerm2, so the next word starts apart.
pub(crate) fn dropped_paths(paths: &[PathBuf], kind: ShellKind) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    Some(
        paths
            .iter()
            .map(|path| quoted_path(path, kind) + " ")
            .collect(),
    )
}

/// The path `bytes` as a POSIX shell reads it. A path of plain characters stays as it is, and
/// a path with another character goes in single quotes. A control character or a byte that
/// isn't UTF-8 would reach the line editor raw, or lose its escape in a bracketed paste, so
/// such a path goes in the ANSI-C quotes `$'…'` that bash and zsh read.
fn posix_quoted(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(path) if path.chars().all(is_plain) => path.to_string(),
        Ok(path) if !path.chars().any(char::is_control) => {
            format!("'{}'", path.replace('\'', r"'\''"))
        }
        Ok(_) | Err(_) => format!("$'{}'", ansi_c_escaped(bytes)),
    }
}

/// `bytes` for the inside of `$'…'`, with each control character and each byte that isn't
/// UTF-8 as an escape.
fn ansi_c_escaped(bytes: &[u8]) -> String {
    bytes
        .utf8_chunks()
        .flat_map(|chunk| {
            let valid = chunk.valid().chars().map(escaped_character);
            let invalid = chunk.invalid().iter().map(|&byte| hex_escaped(byte));
            valid.chain(invalid)
        })
        .collect()
}

/// One character for the inside of `$'…'`.
fn escaped_character(character: char) -> String {
    match character {
        '\t' => r"\t".to_string(),
        '\n' => r"\n".to_string(),
        '\'' | '\\' => format!("\\{character}"),
        control if control.is_control() => control
            .encode_utf8(&mut [0; 4])
            .bytes()
            .map(hex_escaped)
            .collect(),
        other => other.to_string(),
    }
}

/// `byte` as `\xNN`. The shells read at most two hex digits after `\x`, so a digit that
/// follows stays a character of its own.
fn hex_escaped(byte: u8) -> String {
    format!(r"\x{byte:02x}")
}

/// A part of a path as fish reads it: a character inside single quotes, or an escape outside
/// them.
enum FishPart {
    Quoted(char),
    Escape(String),
}

/// The path `bytes` as fish reads it. A path of plain characters stays as it is, and a path
/// with another character goes in single quotes, where fish reads `\\` and `\'` as escapes. fish
/// has no `$'…'`, so a control character and a byte that isn't UTF-8 go between the quoted
/// parts as fish's escapes.
fn fish_quoted(bytes: &[u8]) -> String {
    if let Ok(path) = std::str::from_utf8(bytes)
        && path.chars().all(is_plain)
    {
        return path.to_string();
    }
    let parts = bytes.utf8_chunks().flat_map(|chunk| {
        let valid = chunk.valid().chars().map(|character| {
            if character.is_control() {
                FishPart::Escape(fish_escaped(character))
            } else {
                FishPart::Quoted(character)
            }
        });
        // fish reads `\X` with two hex digits as a byte in fish 3 and fish 4.
        let invalid = chunk
            .invalid()
            .iter()
            .map(|&byte| FishPart::Escape(format!(r"\X{byte:02x}")));
        valid.chain(invalid)
    });
    let (text, in_quotes) = parts.fold(
        (String::with_capacity(bytes.len() + 2), false),
        |(mut text, in_quotes), part| match part {
            FishPart::Quoted(character) => {
                if !in_quotes {
                    text.push('\'');
                }
                if matches!(character, '\\' | '\'') {
                    text.push('\\');
                }
                text.push(character);
                (text, true)
            }
            FishPart::Escape(escape) => {
                if in_quotes {
                    text.push('\'');
                }
                text.push_str(&escape);
                (text, false)
            }
        },
    );
    if in_quotes { text + "'" } else { text }
}

/// The control character `character` as fish's escape. Above `\x7f`, fish 3 rejects `\x` and
/// fish 4 reads it as a byte, so a control character there gets `\u`. An escape is always
/// followed by another escape or a quote, so a digit after it never joins its number.
fn fish_escaped(character: char) -> String {
    match character {
        '\t' => r"\t".to_string(),
        '\n' => r"\n".to_string(),
        ascii if ascii.is_ascii() => format!(r"\x{:02x}", u32::from(ascii)),
        other => format!(r"\u{:04x}", u32::from(other)),
    }
}

/// Whether a POSIX shell reads `character` as itself anywhere in a word of a path.
fn is_plain(character: char) -> bool {
    character.is_alphanumeric() || "/._-+,:@%".contains(character)
}

/// The path as PowerShell reads it. A path of plain characters stays as it is, so a dropped
/// program still runs, and a path with another character goes in single quotes. A control
/// character can't be written inside single quotes, so such a path goes in double quotes, with
/// a subexpression for each control character and a backtick before each special character.
fn powershell_quoted(path: &str) -> String {
    if path.chars().all(is_plain_on_windows) {
        return path.to_string();
    }
    if !path.chars().any(char::is_control) {
        // PowerShell reads the curly single quotes as a straight one, so each is doubled too.
        let inside: String = path
            .chars()
            .flat_map(|character| {
                let count = if "'‘’‚‛".contains(character) {
                    2
                } else {
                    1
                };
                std::iter::repeat_n(character, count)
            })
            .collect();
        return format!("'{inside}'");
    }
    let inside: String = path
        .chars()
        .map(|character| match character {
            // Windows PowerShell 5.1 has no `` `u{…} `` escape, and it reads a subexpression
            // as pwsh does.
            control if control.is_control() => format!("$([char]0x{:x})", u32::from(control)),
            special if "`$\"“”„".contains(special) => format!("`{special}"),
            other => other.to_string(),
        })
        .collect();
    format!("\"{inside}\"")
}

/// The path as cmd reads it. A path of plain characters stays as it is, and a path with
/// another character goes in double quotes, where `^`, `&` and the other special characters
/// are themselves. cmd expands `%NAME%` even inside quotes, so each `%` goes between two
/// quoted parts behind a `^`, which cmd reads as a plain `%` only outside quotes.
fn cmd_quoted(path: &str) -> String {
    if path.chars().all(is_plain_on_windows) {
        return path.to_string();
    }
    path.split('%')
        .map(|part| format!("\"{}\"", with_doubled_trailing_backslashes(part)))
        .collect::<Vec<_>>()
        .join("^%")
}

/// `part` with the backslashes at its end doubled. A program reads `\"` as a quote character,
/// and `\\"` as one backslash and the end of the quotes.
fn with_doubled_trailing_backslashes(part: &str) -> String {
    let trailing = part.len() - part.trim_end_matches('\\').len();
    format!("{part}{}", "\\".repeat(trailing))
}

/// Whether PowerShell and cmd read `character` as itself anywhere in a word of a path.
fn is_plain_on_windows(character: char) -> bool {
    character.is_alphanumeric() || "\\/._-:".contains(character)
}

#[cfg(test)]
mod tests;
