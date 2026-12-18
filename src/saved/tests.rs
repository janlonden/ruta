//! Tests of the saved windows and of the arrangement a launch rebuilds from them. The builders
//! here are `pub(crate)` for the tests of `saved/file.rs` and of `windows`.

use super::*;
use crate::arrangement::tests::poll_commands;
use crate::grid::tests::rect;
use crate::shell_host::{HostId, ListedShell, RunningShells};
use crate::sidebar::View;
use crate::status::{Ending, Mark};
use crate::testing;

/// A saved terminal in `folder`, with the title `name` from a rename.
pub(crate) fn terminal(
    rect: Rect,
    folder: impl Into<PathBuf>,
    name: Option<&str>,
) -> SavedTerminal {
    SavedTerminal {
        rect,
        folder: folder.into(),
        name: name.map(str::to_string),
        shell: None,
    }
}

/// A saved terminal at `rect` that shows shell `shell` of the shell host.
pub(crate) fn hosted(rect: Rect, shell: u64) -> SavedTerminal {
    SavedTerminal {
        shell: Some(ShellId(shell)),
        ..terminal(rect, "/", None)
    }
}

/// The running shell that `terminal` shows, or `None` when it starts a new one.
fn running_shell(terminal: &RestoredTerminal) -> Option<ShellId> {
    match terminal.start {
        TerminalStart::Running(shell) => Some(shell),
        TerminalStart::New { .. } => None,
    }
}

/// The terminal file whose text `terminal` shows above its new shell.
fn terminal_file(terminal: &RestoredTerminal) -> Option<String> {
    match &terminal.start {
        TerminalStart::Running(_) => None,
        TerminalStart::New { terminal_file } => terminal_file.clone(),
    }
}

/// Shell `shell` in the list of the shells that run in a shell host.
pub(crate) fn listed(shell: u64) -> ListedShell {
    ListedShell {
        shell: ShellId(shell),
        pid: 1,
        size: crate::terminal_size::Size {
            columns: 80,
            lines: 24,
            cell_width: 8,
            cell_height: 16,
        },
        scrollback: crate::config::SCROLLBACK_LINES,
        program: crate::testing::sh(),
    }
}

/// Two saved windows: one with bounds, two terminals, a renamed one, a minimized one and the
/// sidebar hidden, and one with a single terminal.
pub(crate) fn two_windows() -> Vec<SavedWindow> {
    vec![
        SavedWindow {
            bounds: Some(WindowBounds {
                x: 10.,
                y: 20.,
                width: 1100.,
                height: 700.,
            }),
            grid: Some(GridSize::new(24, 12).unwrap()),
            terminals: vec![
                terminal(rect(0, 0, 12, 12), "/tmp", None),
                terminal(rect(12, 0, 12, 12), "/usr", Some("logs")),
            ],
            minimized: vec![terminal(rect(12, 6, 12, 6), "/", Some("server"))],
            focused: Some(1),
            sidebar: SidebarState {
                shown: false,
                view: View::ChangesList,
            },
        },
        SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(24, 12).unwrap()),
            terminals: vec![terminal(rect(0, 0, 24, 12), "/tmp", None)],
            minimized: vec![],
            focused: Some(0),
            sidebar: SidebarState {
                shown: true,
                view: View::ChangesList,
            },
        },
    ]
}

/// Three terminals side by side, the second focused, and the third minimized and renamed
/// "server".
fn arrangement() -> Arrangement {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, first) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, third) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_eq!(
        (first, second, third),
        (TerminalId(1), TerminalId(2), TerminalId(3))
    );
    arrangement
        .minimize(third, None)
        .unwrap()
        .started(third, "zsh", Some("server"))
        .unwrap()
        .focus(second)
        .unwrap()
}

fn folder(id: TerminalId) -> PathBuf {
    PathBuf::from(format!("/folder-{}", id.0))
}

#[test]
fn a_saved_window_has_the_grid_size_rectangles_folders_names_minimized_terminals_and_sidebar() {
    let bounds = WindowBounds {
        x: 0.,
        y: 0.,
        width: 800.,
        height: 600.,
    };
    let sidebar = SidebarState {
        shown: false,
        view: View::ChangesList,
    };
    let saved = SavedWindow::new(&arrangement(), Some(bounds), sidebar, folder, |_| None);
    assert_eq!(
        saved,
        SavedWindow {
            bounds: Some(bounds),
            grid: Some(GridSize::new(24, 12).unwrap()),
            terminals: vec![
                terminal(rect(0, 0, 12, 12), "/folder-1", None),
                terminal(rect(12, 0, 12, 12), "/folder-2", None),
            ],
            minimized: vec![terminal(rect(18, 0, 6, 12), "/folder-3", Some("server"))],
            focused: Some(1),
            sidebar,
        }
    );
}

#[test]
fn a_saved_window_records_the_shell_that_each_terminal_shows() {
    let saved = SavedWindow::new(
        &arrangement(),
        None,
        SidebarState::default(),
        folder,
        |id| Some(ShellId(id.0 + 10)),
    );
    let shells: Vec<Option<u64>> = saved
        .terminals
        .iter()
        .chain(&saved.minimized)
        .map(|terminal| Some(terminal.shell?.0))
        .collect();
    assert_eq!(shells, vec![Some(11), Some(12), Some(13)]);
}

#[test]
fn a_terminal_whose_shell_ended_is_gone_and_its_neighbours_grow_into_the_hole() {
    let saved = saved_with(
        vec![
            hosted(rect(0, 0, 8, 12), 1),
            hosted(rect(8, 0, 8, 12), 2),
            terminal(rect(16, 0, 8, 12), "/", None),
        ],
        vec![hosted(rect(0, 0, 12, 12), 3)],
    );
    let restored =
        rebuilt_on_the_saved_size(&saved).without_ended_shells(|shell| shell == ShellId(1));
    let arrangement = &restored.arrangement;
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 12, 12)),
            (TerminalId(3), rect(12, 0, 12, 12))
        ]
    );
    assert_eq!(arrangement.minimized(), vec![]);
    let kept: Vec<(TerminalId, Option<ShellId>)> = restored
        .terminals
        .iter()
        .map(|terminal| (terminal.id, running_shell(terminal)))
        .collect();
    assert_eq!(
        kept,
        vec![(TerminalId(1), Some(ShellId(1))), (TerminalId(3), None)]
    );
}

#[test]
fn a_window_whose_shells_all_ended_is_empty() {
    let saved = saved_with(vec![hosted(rect(0, 0, 24, 12), 1)], vec![]);
    let restored = rebuilt_on_the_saved_size(&saved).without_ended_shells(|_| false);
    assert!(restored.arrangement.is_empty());
    assert_eq!(restored.terminals, vec![]);
}

#[test]
fn a_shell_that_the_saved_file_doesnt_list_is_placed_as_a_new_terminal_is() {
    let saved = saved_with(vec![hosted(rect(0, 0, 24, 12), 1)], vec![]);
    let restored = rebuilt_on_the_saved_size(&saved).with_shells([ShellId(7)]);
    assert_eq!(
        restored.arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 12, 12)),
            (TerminalId(2), rect(12, 0, 12, 12))
        ]
    );
    assert_eq!(
        restored.terminals.last(),
        Some(&RestoredTerminal {
            id: TerminalId(2),
            folder: PathBuf::from("/home"),
            name: None,
            start: TerminalStart::Running(ShellId(7)),
        })
    );
}

#[test]
fn a_shell_with_no_room_on_the_grid_goes_to_the_shelf() {
    let size = GridSize::new(4, 2).unwrap();
    let restored = Restored::empty(size, Path::new("/home")).with_shells([ShellId(7), ShellId(8)]);
    assert_eq!(
        restored.arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![(TerminalId(1), rect(0, 0, 4, 2))]
    );
    assert_eq!(restored.arrangement.minimized(), vec![TerminalId(2)]);
    let shells: Vec<Option<u64>> = restored
        .terminals
        .iter()
        .map(|terminal| Some(running_shell(terminal)?.0))
        .collect();
    assert_eq!(shells, vec![Some(7), Some(8)]);
}

/// The shell host that numbered the shells of the saved files of these tests.
pub(crate) const HOST: HostId = HostId(1);

/// The terminals of each window that `saved` restores while `running` run in the shell host
/// `host`, by their shells.
fn restored_shells_of(saved: &Saved, host: HostId, running: &[u64]) -> Vec<Vec<Option<u64>>> {
    let shells = running.iter().map(|&shell| listed(shell)).collect();
    saved
        .restore(
            GridSize::new(24, 12).unwrap(),
            Path::new("/home"),
            |_| true,
            Some(&RunningShells { host, shells }),
        )
        .iter()
        .map(|window| {
            window
                .restored
                .terminals
                .iter()
                .map(|terminal| Some(running_shell(terminal)?.0))
                .collect()
        })
        .collect()
}

/// The terminals of each window that `saved` restores while `running` run in the shell host
/// that numbered them, by their shells.
fn restored_shells(saved: &Saved, running: &[u64]) -> Vec<Vec<Option<u64>>> {
    restored_shells_of(saved, HOST, running)
}

#[test]
fn a_launch_opens_no_window_whose_shells_all_ended_and_gives_the_first_the_unshown_shells() {
    let saved = Saved {
        windows: vec![
            saved_with(vec![hosted(rect(0, 0, 24, 12), 1)], vec![]),
            saved_with(vec![hosted(rect(0, 0, 24, 12), 2)], vec![]),
        ],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: Some(HOST),
        welcome_seen: false,
    };
    assert_eq!(
        restored_shells(&saved, &[2, 5]),
        vec![vec![Some(2), Some(5)]]
    );
}

#[test]
fn a_launch_on_a_new_shell_host_starts_a_new_shell_in_each_saved_folder() {
    // After a logout or a reboot the shell host is new, and the shells it lists are its own.
    let saved = Saved {
        windows: vec![saved_with(
            vec![
                hosted(rect(0, 0, 12, 12), 1),
                hosted(rect(12, 0, 12, 12), 2),
            ],
            vec![],
        )],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: Some(HOST),
        welcome_seen: false,
    };
    assert_eq!(
        restored_shells_of(&saved, HostId(2), &[]),
        vec![vec![None, None]]
    );
    assert_eq!(
        restored_shells_of(&saved, HostId(2), &[1]),
        vec![vec![None, None, Some(1)]]
    );
}

/// The terminal files whose text the terminals of each window that `saved` restores show,
/// when `running` lists the shells of the shell host, or `None` without one.
fn terminal_files(saved: &Saved, running: Option<&RunningShells>) -> Vec<Vec<Option<String>>> {
    saved
        .restore(
            GridSize::new(24, 12).unwrap(),
            Path::new("/home"),
            |_| true,
            running,
        )
        .iter()
        .map(|window| {
            window
                .restored
                .terminals
                .iter()
                .map(terminal_file)
                .collect()
        })
        .collect()
}

/// A window with a terminal of shell 1, one without a recorded shell and a minimized terminal
/// of shell 3, saved with the shell host `host`.
fn saved_shells_of(host: Option<HostId>) -> Saved {
    Saved {
        windows: vec![saved_with(
            vec![
                hosted(rect(0, 0, 12, 12), 1),
                terminal(rect(12, 0, 12, 12), "/", None),
            ],
            vec![hosted(rect(12, 0, 12, 12), 3)],
        )],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: host,
        welcome_seen: false,
    }
}

#[test]
fn a_launch_on_a_new_shell_host_or_none_shows_the_terminal_file_of_each_saved_shell() {
    let saved = saved_shells_of(Some(HOST));
    let first = Some("0000000000000001-1".to_string());
    let third = Some("0000000000000001-3".to_string());
    assert_eq!(
        terminal_files(&saved, None),
        vec![vec![first.clone(), None, third.clone()]]
    );
    let new_host = RunningShells {
        host: HostId(2),
        shells: Vec::new(),
    };
    assert_eq!(
        terminal_files(&saved, Some(&new_host)),
        vec![vec![first, None, third]]
    );
}

#[test]
fn a_launch_on_the_shell_host_that_numbered_the_saved_shells_reads_no_file() {
    let saved = saved_shells_of(Some(HOST));
    let same_host = RunningShells {
        host: HOST,
        shells: Vec::new(),
    };
    assert_eq!(terminal_files(&saved, Some(&same_host)), vec![vec![None]]);
}

#[test]
fn a_file_saved_without_its_shells_shows_no_terminal_file() {
    // "End all terminals and quit" saves the windows without their shells and shell host.
    let saved = saved_shells_of(Some(HOST)).without_shells();
    assert_eq!(terminal_files(&saved, None), vec![vec![None, None, None]]);
}

#[test]
fn a_launch_without_a_shell_host_starts_a_new_shell_in_each_saved_folder() {
    let saved = Saved {
        windows: vec![saved_with(vec![hosted(rect(0, 0, 24, 12), 1)], vec![])],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: Some(HOST),
        welcome_seen: false,
    };
    let restored = saved.restore(
        GridSize::new(24, 12).unwrap(),
        Path::new("/home"),
        |_| true,
        None,
    );
    assert_eq!(restored.len(), 1);
    assert_eq!(running_shell(&restored[0].restored.terminals[0]), None);
}

#[test]
fn shells_that_no_saved_window_shows_open_a_window_of_their_own() {
    assert_eq!(
        restored_shells(&Saved::default(), &[4, 5]),
        vec![vec![Some(4), Some(5)]]
    );
    assert_eq!(
        restored_shells(&Saved::default(), &[]),
        Vec::<Vec<_>>::new()
    );
}

#[test]
fn the_saved_file_lists_the_shells_of_every_window() {
    let mut windows = two_windows();
    windows[0].minimized[0].shell = Some(ShellId(3));
    windows[1].terminals[0].shell = Some(ShellId(5));
    let saved = Saved {
        windows,
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    assert_eq!(saved.shells(), vec![ShellId(3), ShellId(5)]);
}

#[test]
fn a_rebuilt_window_has_the_saved_rectangles_focus_folders_names_and_shelf() {
    let scratch = testing::folder("rebuild");
    let folder = |id: TerminalId| scratch.join(format!("folder-{}", id.0));
    for id in 1..=3 {
        std::fs::create_dir_all(folder(TerminalId(id))).unwrap();
    }
    let saved = SavedWindow::new(
        &arrangement(),
        None,
        SidebarState::default(),
        folder,
        |_| None,
    );

    let restored = saved.rebuild(
        GridSize::new(24, 12).unwrap(),
        Path::new("/home"),
        Path::is_dir,
    );
    let arrangement = &restored.arrangement;
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 12, 12)),
            (TerminalId(2), rect(12, 0, 12, 12))
        ]
    );
    assert_eq!(arrangement.focused(), Some(TerminalId(2)));
    assert_eq!(arrangement.minimized(), vec![TerminalId(3)]);
    assert_eq!(
        arrangement.minimized_rect(TerminalId(3)),
        Some(rect(18, 0, 6, 12))
    );
    assert_eq!(
        restored.terminals,
        vec![
            RestoredTerminal {
                id: TerminalId(1),
                folder: folder(TerminalId(1)),
                name: None,
                start: TerminalStart::New {
                    terminal_file: None
                },
            },
            RestoredTerminal {
                id: TerminalId(2),
                folder: folder(TerminalId(2)),
                name: None,
                start: TerminalStart::New {
                    terminal_file: None
                },
            },
            RestoredTerminal {
                id: TerminalId(3),
                folder: folder(TerminalId(3)),
                name: Some("server".into()),
                start: TerminalStart::New {
                    terminal_file: None
                },
            },
        ]
    );
}

#[test]
fn a_restored_terminal_starts_with_its_rename_and_minimized_as_it_was() {
    let saved = SavedWindow::new(
        &arrangement(),
        None,
        SidebarState::default(),
        |_| PathBuf::from("/"),
        |_| None,
    );
    let restored = saved.rebuild(GridSize::new(24, 12).unwrap(), Path::new("/"), |_| true);
    let started =
        restored
            .terminals
            .iter()
            .fold(restored.arrangement.clone(), |arrangement, terminal| {
                arrangement
                    .started(terminal.id, "zsh", terminal.name.as_deref())
                    .unwrap()
            });
    // A minimized terminal gets the ended mark when its command ends, and one on the grid
    // does not.
    let after_a_command = |id: TerminalId| {
        let running = poll_commands(&started, &[(id, Some("sleep"))]).unwrap();
        let ended = poll_commands(&running, &[(id, None)]).unwrap();
        ended.status(id).unwrap().clone()
    };

    let on_grid = restored.terminals[0].id;
    assert_eq!(started.status(on_grid).unwrap().name(), None);
    assert_eq!(after_a_command(on_grid).mark(), Mark::Idle);

    let minimized = restored.terminals[2].id;
    assert_eq!(started.status(minimized).unwrap().name(), Some("server"));
    assert_eq!(
        after_a_command(minimized).mark(),
        Mark::Ended(Ending::Finished)
    );
}

#[test]
fn a_folder_that_no_longer_exists_becomes_the_home_folder() {
    let scratch = testing::folder("gone");
    let gone = scratch.join("gone");
    let saved = SavedWindow {
        bounds: None,
        grid: None,
        terminals: vec![
            SavedTerminal {
                rect: rect(0, 0, 12, 12),
                folder: gone,
                name: None,
                shell: None,
            },
            SavedTerminal {
                rect: rect(12, 0, 12, 12),
                folder: scratch.clone(),
                name: None,
                shell: None,
            },
        ],
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState::default(),
    };
    let folders: Vec<PathBuf> = saved
        .rebuild(
            GridSize::new(24, 12).unwrap(),
            Path::new("/home"),
            Path::is_dir,
        )
        .terminals
        .into_iter()
        .map(|terminal| terminal.folder)
        .collect();
    assert_eq!(folders, vec![PathBuf::from("/home"), scratch]);
}

#[test]
fn rectangles_that_dont_fit_the_grid_split_the_terminals_and_the_rest_are_minimized() {
    let scratch = testing::folder("smaller-grid");
    let saved = SavedWindow {
        bounds: None,
        grid: None,
        terminals: vec![
            terminal(rect(0, 0, 8, 12), "/", None),
            terminal(rect(8, 0, 8, 12), "/", None),
            terminal(rect(16, 0, 8, 12), "/", None),
        ],
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState::default(),
    };
    let restored = saved.rebuild(GridSize::new(8, 4).unwrap(), &scratch, Path::is_dir);
    let arrangement = &restored.arrangement;
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 4, 4)),
            (TerminalId(2), rect(4, 0, 4, 4))
        ]
    );
    assert_eq!(arrangement.minimized(), vec![TerminalId(3)]);
    assert_eq!(arrangement.focused(), Some(TerminalId(1)));
    assert_eq!(restored.terminals.len(), 3);
}

#[test]
fn a_window_saved_on_another_grid_size_scales_its_rectangles_to_the_new_size() {
    let scratch = testing::folder("scaled-grid");
    let saved = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: vec![
            terminal(rect(0, 0, 8, 12), "/", None),
            terminal(rect(8, 0, 16, 12), "/", None),
        ],
        minimized: vec![],
        focused: Some(1),
        sidebar: SidebarState::default(),
    };
    let restored = saved.rebuild(GridSize::new(12, 6).unwrap(), &scratch, Path::is_dir);
    let arrangement = &restored.arrangement;
    assert_eq!(arrangement.grid().size(), GridSize::new(12, 6).unwrap());
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 4, 6)),
            (TerminalId(2), rect(4, 0, 8, 6))
        ]
    );
    assert_eq!(arrangement.focused(), Some(TerminalId(2)));
}

#[test]
fn a_minimized_terminal_saved_on_half_the_grid_restores_to_the_same_share() {
    let scratch = testing::folder("scaled-minimized");
    // The terminals on the grid are full width, so a restore that falls back to a split
    // gives a quarter of the grid and not the right half.
    let saved = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: vec![
            terminal(rect(0, 0, 24, 6), "/", None),
            terminal(rect(0, 6, 24, 6), "/", None),
        ],
        minimized: vec![terminal(rect(12, 0, 12, 12), "/", None)],
        focused: Some(1),
        sidebar: SidebarState::default(),
    };
    let restored = saved.rebuild(GridSize::new(48, 12).unwrap(), &scratch, Path::is_dir);
    let arrangement = restored
        .arrangement
        .restore(TerminalId(3), CellShape::SQUARE)
        .unwrap();
    assert_eq!(
        arrangement.grid().rect(TerminalId(3)),
        Some(rect(24, 0, 24, 12))
    );
}

#[test]
fn a_terminal_that_no_longer_fits_goes_to_the_shelf_with_its_rectangle_scaled() {
    let scratch = testing::folder("refused-scaled");
    // Six terminals at the smallest width fill 24 columns and can't scale down to 20, so
    // the grid opens them one by one and has room for five.
    let saved = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: (0..6)
            .map(|index| terminal(rect(index * 4, 0, 4, 12), "/", None))
            .collect(),
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState::default(),
    };
    let restored = saved.rebuild(GridSize::new(20, 12).unwrap(), &scratch, Path::is_dir);
    let arrangement = &restored.arrangement;
    let refused: Vec<(TerminalId, Option<Rect>)> = arrangement
        .minimized()
        .into_iter()
        .map(|id| (id, arrangement.minimized_rect(id)))
        .collect();
    assert_eq!(refused, vec![(TerminalId(6), Some(rect(17, 0, 3, 12)))]);
}

/// The window that `saved` rebuilds on a grid of 24 by 12 with the home folder `/home`.
fn rebuilt_on_the_saved_size(saved: &SavedWindow) -> Restored {
    saved.rebuild(GridSize::new(24, 12).unwrap(), Path::new("/home"), |_| true)
}

/// Asserts that `restored` is the window of a first launch: one terminal over the whole
/// grid in the home folder `/home`.
fn assert_first_launch(restored: &Restored) {
    let arrangement = &restored.arrangement;
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![(TerminalId(1), rect(0, 0, 24, 12))]
    );
    assert_eq!(arrangement.minimized(), vec![]);
    assert_eq!(arrangement.focused(), Some(TerminalId(1)));
    assert_eq!(
        restored.terminals,
        vec![RestoredTerminal {
            id: TerminalId(1),
            folder: PathBuf::from("/home"),
            name: None,
            start: TerminalStart::New {
                terminal_file: None
            },
        }]
    );
}

/// A window saved on a grid of 24 by 12 with `terminals` and `minimized`.
pub(crate) fn saved_with(
    terminals: Vec<SavedTerminal>,
    minimized: Vec<SavedTerminal>,
) -> SavedWindow {
    SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals,
        minimized,
        focused: Some(0),
        sidebar: SidebarState::default(),
    }
}

#[test]
fn a_saved_terminal_whose_right_edge_overflows_opens_the_window_of_a_first_launch() {
    let saved = saved_with(
        vec![
            terminal(rect(0, 0, 12, 12), "/tmp", None),
            terminal(rect(65533, 0, 4, 12), "/tmp", Some("logs")),
        ],
        vec![],
    );
    assert_first_launch(&rebuilt_on_the_saved_size(&saved));
}

#[test]
fn a_saved_terminal_outside_the_saved_grid_opens_the_window_of_a_first_launch() {
    let saved = saved_with(
        vec![
            terminal(rect(0, 0, 12, 12), "/tmp", None),
            terminal(rect(20, 0, 8, 12), "/tmp", None),
        ],
        vec![],
    );
    assert_first_launch(&rebuilt_on_the_saved_size(&saved));
}

#[test]
fn a_minimized_terminal_outside_the_saved_grid_opens_the_window_of_a_first_launch() {
    let saved = saved_with(
        vec![terminal(rect(0, 0, 24, 12), "/tmp", None)],
        vec![terminal(rect(0, 65534, 4, 2), "/tmp", None)],
    );
    assert_first_launch(&rebuilt_on_the_saved_size(&saved));
}

#[test]
fn a_saved_terminal_outside_the_largest_grid_opens_a_first_launch_when_no_grid_was_saved() {
    let saved = SavedWindow {
        grid: None,
        ..saved_with(vec![terminal(rect(65533, 0, 4, 12), "/tmp", None)], vec![])
    };
    assert_first_launch(&rebuilt_on_the_saved_size(&saved));
}

#[test]
fn a_saved_grid_smaller_than_one_terminal_is_dropped_and_its_window_kept() {
    let saved = Saved {
        windows: two_windows(),
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    let text = serde_json::to_string(&saved)
        .unwrap()
        .replace(r#""columns":24,"rows":12"#, r#""columns":2,"rows":1"#);
    let windows = Saved::from_json(&text).unwrap().windows;
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].grid, None);
    assert_eq!(windows[0].terminals, two_windows()[0].terminals);
}

#[test]
fn on_macos_the_file_is_in_application_support() {
    assert_eq!(
        macos_path(Some(Path::new("/Users/jan"))),
        Some(PathBuf::from(
            "/Users/jan/Library/Application Support/ruta/windows.json"
        ))
    );
    assert_eq!(macos_path(None), None);
}

#[test]
fn on_windows_the_file_is_in_the_ruta_folder_of_local_app_data() {
    assert_eq!(
        windows_path(Some(Path::new("/Users/jan/AppData/Local"))),
        Some(PathBuf::from("/Users/jan/AppData/Local/ruta/windows.json"))
    );
    assert_eq!(windows_path(None), None);
}

#[test]
fn on_linux_the_file_is_in_xdg_state_home_or_else_in_local_state() {
    let home = Some(Path::new("/home/jan"));
    assert_eq!(
        linux_path(home, Some(Path::new("/var/state"))),
        Some(PathBuf::from("/var/state/ruta/windows.json"))
    );
    assert_eq!(
        linux_path(home, None),
        Some(PathBuf::from("/home/jan/.local/state/ruta/windows.json"))
    );
    // The XDG spec says to ignore a relative path.
    assert_eq!(
        linux_path(home, Some(Path::new("state"))),
        Some(PathBuf::from("/home/jan/.local/state/ruta/windows.json"))
    );
    assert_eq!(linux_path(None, None), None);
}
