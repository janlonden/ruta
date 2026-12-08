//! The line that opens a file in the editor, from `docs/design.md`, section "Sidebar". This
//! module is in the pure core.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::command::Platform;
use crate::position::Position;
use crate::shell_program::ShellKind;
use crate::shell_quoting;

/// The editor command on macOS and Linux when the config file names none. The login shell
/// expands it, so an `EDITOR` set in the shell's startup files counts.
const DEFAULT_EDITOR_POSIX: &str = "${EDITOR:-vi}";
/// The editor on Windows when the config file and `EDITOR` name none: Microsoft Edit, which
/// Windows 11 has since 25H2.
const DEFAULT_EDITOR_WINDOWS: &str = "edit";

/// The editor command when the config file names none, with `environment` the value of
/// `EDITOR` that the app has. PowerShell and cmd can't expand `${EDITOR:-vi}`, so on Windows the
/// app reads `EDITOR` itself.
pub(crate) fn default_editor(platform: Platform, environment: Option<&str>) -> &str {
    match platform {
        Platform::MacOs | Platform::Linux => DEFAULT_EDITOR_POSIX,
        Platform::Windows => environment
            .filter(|editor| !editor.is_empty())
            .unwrap_or(DEFAULT_EDITOR_WINDOWS),
    }
}

/// The folder of the new terminal that opens `path` in the editor: `root`, the root of the file
/// tree, or the file's folder when the sidebar has no root.
pub(crate) fn folder(root: Option<&Path>, path: &Path) -> PathBuf {
    root.or_else(|| path.parent()).unwrap_or(path).to_path_buf()
}

/// The line to type into the new terminal's shell, of `kind`, whose quoting the path follows.
/// The quoted path goes in place of `{file}`, or after the command when it has no `{file}`.
/// `{line}` and `{column}` become the numbers of `at`, and `1` for a number it lacks. Typing
/// the line keeps the shell when the editor quits, and shows why an editor did not start. The
/// line ends with the platform's Enter key.
pub(crate) fn line(
    editor: &str,
    path: &Path,
    at: Option<Position>,
    kind: ShellKind,
    platform: Platform,
) -> String {
    let quoted = shell_quoting::quoted_path(path, kind);
    let line = at.map_or(1, |at| at.line).to_string();
    let column = at.and_then(|at| at.column).unwrap_or(1).to_string();
    let command: String = parts(editor)
        .map(|part| match part {
            Part::Text(text) => Cow::Borrowed(text),
            Part::Placeholder(Placeholder::File) => Cow::Borrowed(quoted.as_str()),
            Part::Placeholder(Placeholder::Line) => Cow::Borrowed(line.as_str()),
            Part::Placeholder(Placeholder::Column) => Cow::Borrowed(column.as_str()),
            Part::Unknown(name) => Cow::Owned(format!("{{{name}}}")),
        })
        .collect();
    let end = platform.enter();
    if parts(editor).any(|part| part == Part::Placeholder(Placeholder::File)) {
        format!("{command}{end}")
    } else {
        format!("{command} {quoted}{end}")
    }
}

/// The problems of the placeholders in `editor`, one for each word of letters in braces that
/// names no placeholder.
pub(crate) fn placeholder_problems(editor: &str) -> impl Iterator<Item = String> + '_ {
    parts(editor).filter_map(|part| match part {
        Part::Unknown(name) => Some(format!(
            "editor: there is no placeholder {{{name}}}, only {{file}}, {{line}} and {{column}}"
        )),
        Part::Text(_) | Part::Placeholder(_) => None,
    })
}

/// A placeholder that the editor command may hold (`docs/design.md`, Sidebar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placeholder {
    File,
    Line,
    Column,
}

impl Placeholder {
    /// The placeholder written `{name}`, or `None` when there is no such placeholder.
    fn named(name: &str) -> Option<Self> {
        match name {
            "file" => Some(Self::File),
            "line" => Some(Self::Line),
            "column" => Some(Self::Column),
            _ => None,
        }
    }
}

/// A piece of the editor command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part<'a> {
    /// Text that the shell reads as it is.
    Text(&'a str),
    Placeholder(Placeholder),
    /// A word of letters in braces that names no placeholder, such as `{path}`.
    Unknown(&'a str),
}

/// The pieces of `command`. A placeholder is a word of ASCII letters in braces. A brace after
/// `$` is the shell's, as in `${EDITOR}`, and so is a brace around other text, as in
/// `${EDITOR:-vi}` or `{a,b}`.
fn parts(command: &str) -> impl Iterator<Item = Part<'_>> {
    let first = command.split('{').next().map(Part::Text);
    let pairs = command.split('{').zip(command.split('{').skip(1));
    first
        .into_iter()
        .chain(pairs.flat_map(|(before, chunk)| after_brace(before, chunk)))
}

/// The pieces of `chunk`, the text between a brace and the next, with `before` the text
/// before the brace.
fn after_brace<'a>(before: &str, chunk: &'a str) -> [Part<'a>; 2] {
    let named = chunk.split_once('}').filter(|(name, _)| {
        !before.ends_with('$')
            && !name.is_empty()
            && name.bytes().all(|byte| byte.is_ascii_alphabetic())
    });
    match named {
        Some((name, rest)) => [
            Placeholder::named(name).map_or(Part::Unknown(name), Part::Placeholder),
            Part::Text(rest),
        ],
        None => [Part::Text("{"), Part::Text(chunk)],
    }
}

#[cfg(test)]
mod tests;
