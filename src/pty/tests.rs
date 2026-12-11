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
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;

use alacritty_terminal::tty;

use super::hosted::{open_again_when_redriven, tty_options};
use crate::shell_integration::ShellIntegration;
use crate::testing;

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
fn every_shell_gets_the_variables_that_name_ruta() {
    let options = tty_options(
        &testing::sh(),
        &BTreeMap::new(),
        &testing::folder("named"),
        ShellIntegration::Off,
        None,
    );
    let variable = |name: &str| options.env.get(name).map(String::as_str);
    assert_eq!(variable("TERM_PROGRAM"), Some("ruta"));
    assert_eq!(
        variable("TERM_PROGRAM_VERSION"),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(variable("RUTA"), Some("1"));
}

#[test]
fn the_env_table_wins_over_the_variables_that_name_ruta() {
    let user_env = BTreeMap::from([("TERM_PROGRAM".to_string(), "other".to_string())]);
    let options = tty_options(
        &testing::sh(),
        &user_env,
        &testing::folder("named-env"),
        ShellIntegration::Off,
        None,
    );
    let variable = |name: &str| options.env.get(name).map(String::as_str);
    assert_eq!(variable("TERM_PROGRAM"), Some("other"));
    assert_eq!(variable("RUTA"), Some("1"));
}

#[test]
fn without_shell_integration_powershell_and_cmd_start_with_nothing_of_rutas() {
    let folder = Path::new("C:/Users/jan");
    for (program, argument) in [("pwsh.exe", "-NoLogo"), ("cmd.exe", "/d")] {
        let shell = Shell {
            program: program.into(),
            args: vec![argument.into()],
        };
        let off = tty_options(
            &shell,
            &BTreeMap::new(),
            folder,
            ShellIntegration::Off,
            None,
        );
        assert_eq!(
            off.shell,
            Some(tty::Shell::new(program.into(), vec![argument.into()])),
            "{program}"
        );
        assert!(!off.env.contains_key("PROMPT"), "{program}");
        let on = tty_options(&shell, &BTreeMap::new(), folder, ShellIntegration::On, None);
        assert_ne!(on, off, "{program}");
    }
}

#[test]
fn shell_integration_keeps_the_env_tables_variables_as_the_users_own() {
    let startup_files = Path::new("/tmp/ruta.shell-integration");
    let env = |program: &str, user_env: &[(&str, &str)]| {
        let shell = Shell {
            program: program.into(),
            args: Vec::new(),
        };
        let user_env = user_env
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        tty_options(
            &shell,
            &user_env,
            Path::new("/"),
            ShellIntegration::On,
            Some(startup_files),
        )
        .env
    };
    let zsh = env("/bin/zsh", &[("ZDOTDIR", "/home/jan/zsh")]);
    assert_eq!(zsh["ZDOTDIR"], "/tmp/ruta.shell-integration/zsh");
    assert_eq!(zsh["RUTA_ZSH_ZDOTDIR"], "/home/jan/zsh");
    let fish = env("/usr/bin/fish", &[("XDG_DATA_DIRS", "/opt/share")]);
    assert_eq!(
        fish["XDG_DATA_DIRS"],
        "/tmp/ruta.shell-integration:/opt/share"
    );
    let cmd = env("cmd.exe", &[("PROMPT", "env$G")]);
    assert_eq!(cmd["PROMPT"], "$e]9;9;$P$e\\env$G");
}

/// The values of the variables in `env` whose name is `name` in any case, as Windows reads
/// names.
#[cfg(windows)]
fn values_in_any_case<'a>(
    env: &'a std::collections::HashMap<String, String>,
    name: &str,
) -> Vec<&'a str> {
    env.iter()
        .filter(|(variable, _)| variable.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
        .collect()
}

#[cfg(windows)]
#[test]
fn on_windows_the_env_table_wins_whatever_the_case_of_its_names() {
    let cmd = Shell {
        program: "cmd.exe".into(),
        args: Vec::new(),
    };
    let env = |user_env: &[(&str, &str)]| {
        let user_env = user_env
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        tty_options(
            &cmd,
            &user_env,
            Path::new("C:/"),
            ShellIntegration::On,
            None,
        )
        .env
    };
    assert_eq!(
        values_in_any_case(&env(&[("prompt", "X> ")]), "PROMPT"),
        ["$e]9;9;$P$e\\X> "]
    );
    assert_eq!(
        values_in_any_case(&env(&[("term", "dumb")]), "TERM"),
        ["dumb"]
    );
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
