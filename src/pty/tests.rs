//! The tests of the shell that a terminal runs. `posix` starts real shells on real PTYs,
//! `conpty` starts `cmd.exe` on real Windows pseudo consoles, and `shell_integration` starts
//! cmd and PowerShell there to follow their folder.

use super::*;

#[cfg(windows)]
mod conpty;
#[cfg(unix)]
mod posix;
#[cfg(windows)]
mod shell_integration;

/// The size of the PTYs that the tests start.
const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};
