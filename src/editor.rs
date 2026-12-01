//! The line that opens a file in the editor, from `docs/design.md`, section "Sidebar". This
//! module is in the pure core.

use std::path::{Path, PathBuf};

/// The editor command when the config file names none. The login shell expands it, so an
/// `EDITOR` set in the shell's startup files counts.
const DEFAULT_EDITOR: &str = "${EDITOR:-vi}";

/// The folder of the new terminal that opens `path` in `editor`, and the line to type into its
/// shell. The terminal starts in `root`, the root of the file tree, or in the file's folder
/// when the sidebar has no root. Typing the line keeps the shell when the editor quits, and
/// shows why an editor did not start.
pub(crate) fn open_in_editor(
    editor: Option<&str>,
    root: Option<&Path>,
    path: &Path,
) -> (PathBuf, String) {
    let folder = root.or_else(|| path.parent()).unwrap_or(path).to_path_buf();
    let editor = editor.unwrap_or(DEFAULT_EDITOR);
    let line = format!("{editor} {}\n", shell_quote(&path.display().to_string()));
    (folder, line)
}

/// `text` in single quotes for a POSIX shell, fish and zsh.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests;
