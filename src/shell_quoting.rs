//! Paths quoted for a POSIX shell, as a drop of files on a terminal and "Open in editor" type
//! them. This module is in the pure core.

use std::path::{Path, PathBuf};

/// The text that a drop of `paths` on a terminal types, which `keys::paste` then sends
/// (`docs/design.md`, Mouse), or `None` for a drop of no paths. A space follows the last path,
/// as in Terminal.app and iTerm2, so the next word starts apart.
pub(crate) fn dropped_paths(paths: &[PathBuf]) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    Some(paths.iter().map(|path| quoted_path(path) + " ").collect())
}

/// `path` as a POSIX shell reads it, byte for byte.
pub(crate) fn quoted_path(path: &Path) -> String {
    quoted(path.as_os_str().as_encoded_bytes())
}

/// The path `bytes` as a POSIX shell reads it. A path of plain characters stays as it is, and
/// a path with another character goes in single quotes. A control character or a byte that
/// isn't UTF-8 would reach the line editor raw, or lose its escape in a bracketed paste, so
/// such a path goes in the ANSI-C quotes `$'…'` that bash and zsh read.
fn quoted(bytes: &[u8]) -> String {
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

/// Whether a POSIX shell reads `character` as itself anywhere in a word of a path.
fn is_plain(character: char) -> bool {
    character.is_alphanumeric() || "/._-+,:@%".contains(character)
}

#[cfg(test)]
mod tests;
