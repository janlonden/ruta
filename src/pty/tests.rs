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

use std::cell::Cell;
use std::io;
use std::rc::Rc;

use alacritty_terminal::tty;

use super::hosted::{ShellIntegration, open_again_when_redriven, tty_options};

/// An open that fails with `errors` in turn, and then gives its number of tries, and how many
/// times it ran.
fn failing_open(errors: Vec<io::Error>) -> (impl FnMut() -> io::Result<usize>, Rc<Cell<usize>>) {
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    let mut errors = errors.into_iter();
    let open = move || {
        counted.set(counted.get() + 1);
        errors.next().map_or(Ok(counted.get()), Err)
    };
    (open, runs)
}

#[test]
fn an_open_that_the_kernel_asks_to_redo_runs_again() {
    let redo = || io::Error::from_raw_os_error(-6);
    let (open, _) = failing_open(vec![redo(), redo()]);
    assert_eq!(open_again_when_redriven(open).unwrap(), 3);
}

#[test]
fn an_open_that_fails_otherwise_runs_once() {
    let (open, runs) = failing_open(vec![io::Error::from(io::ErrorKind::NotFound)]);
    assert!(open_again_when_redriven(open).is_err());
    assert_eq!(runs.get(), 1);
}

#[test]
fn an_open_that_the_kernel_asks_to_redo_every_time_stops_after_ten_tries() {
    let (open, runs) = failing_open((0..20).map(|_| io::Error::from_raw_os_error(-6)).collect());
    assert_eq!(
        open_again_when_redriven(open).unwrap_err().raw_os_error(),
        Some(-6)
    );
    assert_eq!(runs.get(), 10);
}

#[test]
fn without_shell_integration_powershell_and_cmd_start_with_nothing_of_rutas() {
    let folder = Path::new("C:/Users/jan");
    for (program, argument) in [("pwsh.exe", "-NoLogo"), ("cmd.exe", "/d")] {
        let shell = Shell {
            program: program.into(),
            args: vec![argument.into()],
        };
        let off = tty_options(&shell, folder, ShellIntegration::Off);
        assert_eq!(
            off.shell,
            Some(tty::Shell::new(program.into(), vec![argument.into()])),
            "{program}"
        );
        assert!(!off.env.contains_key("PROMPT"), "{program}");
        let on = tty_options(
            &shell,
            folder,
            ShellIntegration::On {
                startup_files: None,
            },
        );
        assert_ne!(on, off, "{program}");
    }
}

/// The size of the PTYs that the tests start.
const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// The text on the screen of `pty`, one line per row.
fn screen_text(pty: &Pty) -> String {
    let term = pty.term().lock();
    let mut text = String::new();
    let mut line = None;
    for cell in term.renderable_content().display_iter {
        if line.is_some() && line != Some(cell.point.line) {
            text.push('\n');
        }
        line = Some(cell.point.line);
        text.push(cell.c);
    }
    text
}
