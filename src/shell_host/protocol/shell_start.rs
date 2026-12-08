//! What a new shell starts with, which a window builds and the shell host starts the shell
//! from, and its bytes in `ToHost::Open`. This module is in the pure core.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{Fields, Frame};
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;
use crate::terminal_size::Size;

/// The start of a new shell: `shell` with the variables of `env` on top of Ruta's own in
/// `folder` on a new PTY of `size`, with `shell_integration`. The shell host's terminal and the
/// window's keep `scrollback` lines (`docs/design.md`, Terminal features), and both parse
/// `restored_text` before the shell's output: the text that a terminal shows above its new
/// shell after a restart. It is empty for every other new shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShellStart {
    pub(crate) shell: Shell,
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) folder: PathBuf,
    pub(crate) size: Size,
    pub(crate) scrollback: usize,
    pub(crate) restored_text: Vec<u8>,
    pub(crate) shell_integration: ShellIntegration,
}

impl ShellStart {
    /// `frame` with the start's fields after it.
    pub(super) fn encode(&self, frame: Frame) -> Frame {
        let frame = self.shell.args.iter().fold(
            frame
                .bytes(self.shell.program.as_bytes())
                .number(self.shell.args.len() as u32),
            |frame, arg| frame.bytes(arg.as_bytes()),
        );
        self.env
            .iter()
            .fold(
                frame.number(self.env.len() as u32),
                |frame, (name, value)| frame.bytes(name.as_bytes()).bytes(value.as_bytes()),
            )
            .path(&self.folder)
            .size(self.size)
            .number(self.scrollback as u32)
            .bytes(&self.restored_text)
            .number(u32::from(self.shell_integration == ShellIntegration::On))
    }

    /// The start that `encode` wrote at the front of `fields`, and the fields after it.
    pub(super) fn decode(fields: Fields<'_>) -> Option<(ShellStart, Fields<'_>)> {
        let (program, fields) = fields.string()?;
        let (count, fields) = fields.number()?;
        let (args, fields) = fields.list(count, Fields::string)?;
        let (count, fields) = fields.number()?;
        let (env, fields) = fields.list(count, Fields::variable)?;
        let (folder, fields) = fields.path()?;
        let (size, fields) = fields.size()?;
        let (scrollback, fields) = fields.number()?;
        let (restored_text, fields) = fields.bytes()?;
        let (on, rest) = fields.flag()?;
        let shell_integration = if on {
            ShellIntegration::On
        } else {
            ShellIntegration::Off
        };
        let start = ShellStart {
            shell: Shell { program, args },
            env: env.into_iter().collect(),
            folder,
            size,
            scrollback: scrollback as usize,
            restored_text: restored_text.to_vec(),
            shell_integration,
        };
        Some((start, rest))
    }
}
