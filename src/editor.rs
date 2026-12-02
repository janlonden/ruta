//! The line that opens a file in the editor, from `docs/design.md`, section "Sidebar". This
//! module is in the pure core.

use std::path::{Path, PathBuf};

use crate::command::Platform;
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
/// Typing the line keeps the shell when the editor quits, and shows why an editor did not
/// start. On Windows the line ends with `\r`, the byte of the Enter key, because `ConPTY` may
/// read a line feed as another key.
pub(crate) fn line(editor: &str, path: &Path, kind: ShellKind, platform: Platform) -> String {
    let end = match platform {
        Platform::MacOs | Platform::Linux => '\n',
        Platform::Windows => '\r',
    };
    format!("{editor} {}{end}", shell_quoting::quoted_path(path, kind))
}

#[cfg(test)]
mod tests;
