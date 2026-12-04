//! Tests of how the app ends and what a window's close button does.

use super::*;

fn restart(shells: Shells) -> Ending {
    Ending::Restart(PathBuf::from("/Applications/Ruta.app"), shells)
}

/// The confirmation of `ending` while two commands run.
fn asked(ending: &Ending) -> Option<Confirmation> {
    ending.confirmation(|| 2)
}

#[test]
fn a_quit_and_a_restart_that_keeps_the_shells_ask_nothing() {
    assert_eq!(asked(&Ending::Quit), None);
    assert_eq!(asked(&restart(Shells::Kept)), None);
    assert_eq!(asked(&Ending::LeaveOtherVersion), None);
}

#[test]
fn ending_every_terminal_asks_about_the_running_commands() {
    assert_eq!(
        asked(&Ending::EndAll),
        Some(Confirmation {
            message: "2 commands are running.".into(),
            detail: Some("Quitting ends them.".into()),
            answer: "Quit",
        })
    );
    assert_eq!(Ending::EndAll.confirmation(|| 0), None);
}

#[test]
fn only_ending_every_terminal_counts_the_running_commands() {
    let counted = |ending: Ending| {
        let mut counted = false;
        ending.confirmation(|| {
            counted = true;
            0
        });
        counted
    };
    assert!(counted(Ending::EndAll));
    assert!(!counted(Ending::Quit));
    assert!(!counted(restart(Shells::Ended(1))));
}

#[test]
fn a_restart_that_ends_terminals_asks_how_many() {
    let question = Some(Confirmation {
        message: "Restarting ends 3 terminals.".into(),
        detail: None,
        answer: "Restart",
    });
    assert_eq!(asked(&restart(Shells::Ended(3))), question);
    assert_eq!(asked(&restart(Shells::OtherVersionEnded(3))), question);
    assert_eq!(asked(&restart(Shells::Ended(0))), None);
}

#[test]
fn cancel_leaves_the_app_running_except_at_a_launch_that_found_another_version() {
    assert_eq!(Ending::EndAll.cancelled(), None);
    assert_eq!(restart(Shells::Ended(2)).cancelled(), None);
    assert_eq!(
        restart(Shells::OtherVersionEnded(2)).cancelled(),
        Some(Ending::LeaveOtherVersion)
    );
}

#[test]
fn each_ending_saves_deals_with_the_shells_and_quits_or_restarts() {
    let path = PathBuf::from("/Applications/Ruta.app");
    let plan = |save, shells, then| Plan { save, shells, then };
    let restarts = Then::Restart(path.clone());
    let cases = [
        (
            Ending::Quit,
            plan(Save::WithShells, ShellsAtEnd::Leave, Then::Quit),
        ),
        (
            Ending::EndAll,
            plan(Save::WithoutShells, ShellsAtEnd::EndAll, Then::Quit),
        ),
        (
            restart(Shells::Kept),
            plan(Save::WithShells, ShellsAtEnd::Leave, restarts.clone()),
        ),
        (
            restart(Shells::Ended(1)),
            plan(Save::WithoutShells, ShellsAtEnd::EndAll, restarts.clone()),
        ),
        (
            restart(Shells::OtherVersionEnded(1)),
            plan(Save::WithoutShells, ShellsAtEnd::EndOtherVersion, restarts),
        ),
        (
            Ending::LeaveOtherVersion,
            plan(Save::Nothing, ShellsAtEnd::Leave, Then::Quit),
        ),
    ];
    for (ending, expected) in cases {
        assert_eq!(ending.clone().plan(), expected, "{ending:?}");
    }
}

#[test]
fn the_last_window_closes_with_its_terminals_kept_and_asks_nothing() {
    assert_eq!(Close::of(0, || true), Close::KeepTerminals);
}

#[test]
fn one_of_several_windows_asks_first_only_while_a_command_runs() {
    assert_eq!(Close::of(1, || false), Close::EndTerminals);
    assert_eq!(
        Close::of(2, || true),
        Close::AskFirst(Confirmation {
            message: "A command is running in this window.".into(),
            detail: Some("Closing the window ends it.".into()),
            answer: "Close",
        })
    );
}
