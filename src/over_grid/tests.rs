//! Tests of the transitions of what a window draws over the grid.

use super::*;
use crate::command::Command;
use crate::grid::Direction;
use crate::preview::Place;

/// The boxes of the tests. `Kind` stands for the window's view of each box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Palette,
    Settings,
    FileSearch,
    ThemePicker,
}

type State = OverGrid<Kind, &'static str>;

/// The keyboard in `keyboard` with the sidebar shown.
fn at(keyboard: Keyboard) -> KeyboardAt {
    KeyboardAt {
        keyboard,
        sidebar_shown: true,
        preview_place: Place::Over,
        window_has_it: false,
    }
}

/// The keyboard in `keyboard` with the sidebar shown and the preview beside the grid.
fn beside(keyboard: Keyboard) -> KeyboardAt {
    KeyboardAt {
        preview_place: Place::Beside,
        ..at(keyboard)
    }
}

/// The state after `steps` from nothing over the grid, and the outcome of the last step.
fn run(steps: Vec<(Transition<Kind, &'static str>, KeyboardAt)>) -> (State, Outcome<Kind>) {
    steps.into_iter().fold(
        (State::default(), Outcome::stay()),
        |(state, _), (transition, at)| state.apply(transition, at),
    )
}

/// A box has the keyboard, so GPUI has it in none of the parts.
fn in_box() -> KeyboardAt {
    at(Keyboard::Grid)
}

#[test]
fn opening_a_box_in_place_of_another_closes_it_and_keeps_where_the_first_opened_from() {
    let (state, outcome) = run(vec![
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Sidebar)),
        (Transition::OpenBox(Kind::Settings), in_box()),
    ]);
    assert_eq!(state.open_box(), Some(&Kind::Settings));
    assert_eq!(outcome.closed, vec![Kind::Palette]);
    let (_, outcome) = state.apply(Transition::CloseBox, in_box());
    assert_eq!(outcome.keyboard, KeyboardTo::Sidebar);
}

#[test]
fn esc_in_a_box_that_opened_from_a_terminal_gives_the_keyboard_back_to_the_terminal() {
    let (opened, outcome) =
        State::default().apply(Transition::OpenBox(Kind::Palette), at(Keyboard::Grid));
    assert_eq!(outcome.keyboard, KeyboardTo::Box);
    assert_eq!(opened.open_box(), Some(&Kind::Palette));
    let (closed, outcome) = opened.apply(Transition::CloseBox, at(Keyboard::Grid));
    assert_eq!(closed.open_box(), None);
    assert_eq!(
        outcome,
        Outcome {
            keyboard: KeyboardTo::Terminal,
            closed: vec![Kind::Palette]
        }
    );
}

#[test]
fn the_preview_opened_from_a_box_closes_the_box_and_takes_the_keyboard() {
    let (state, outcome) = run(vec![
        (Transition::OpenBox(Kind::FileSearch), at(Keyboard::Sidebar)),
        (
            Transition::OpenPreview("file", Opener::FileSearch),
            in_box(),
        ),
    ]);
    assert_eq!(
        outcome,
        Outcome {
            keyboard: KeyboardTo::Preview,
            closed: vec![Kind::FileSearch]
        }
    );
    assert_eq!(state.open_box(), None);
    assert_eq!(state.preview(), Some(&"file"));
}

#[test]
fn esc_in_the_preview_of_a_box_gives_the_keyboard_to_the_focused_terminal() {
    for opener in [Opener::FileSearch, Opener::SearchInFiles, Opener::Terminal] {
        let (state, outcome) = run(vec![
            (
                Transition::OpenPreview("file", opener),
                at(Keyboard::Sidebar),
            ),
            (Transition::ClosePreview, at(Keyboard::Preview)),
        ]);
        assert_eq!(outcome.keyboard, KeyboardTo::Terminal, "{opener:?}");
        assert_eq!(state.preview(), None);
    }
}

#[test]
fn esc_in_the_preview_of_the_sidebar_gives_the_keyboard_back_to_the_shown_sidebar() {
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::ClosePreview, at(Keyboard::Preview)),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::SidebarSelecting);
    let hidden = KeyboardAt {
        keyboard: Keyboard::Preview,
        sidebar_shown: false,
        preview_place: Place::Over,
        window_has_it: false,
    };
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::ClosePreview, hidden),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Terminal);
}

#[test]
fn closing_the_preview_while_the_sidebar_has_the_keyboard_leaves_it_there() {
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Terminal),
            at(Keyboard::Grid),
        ),
        (Transition::ClosePreview, at(Keyboard::Sidebar)),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::SidebarSelecting);
}

#[test]
fn a_box_opened_from_the_preview_gives_the_keyboard_back_to_it() {
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Preview)),
        (Transition::CloseBox, in_box()),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Preview);
}

#[test]
fn a_box_whose_part_closed_in_the_meantime_gives_the_keyboard_to_the_focused_terminal() {
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Preview)),
        (Transition::ClosePreview, in_box()),
        (Transition::CloseBox, in_box()),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Terminal);
    let hidden = KeyboardAt {
        keyboard: Keyboard::Grid,
        sidebar_shown: false,
        preview_place: Place::Over,
        window_has_it: false,
    };
    let (_, outcome) = run(vec![
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Sidebar)),
        (Transition::CloseBox, hidden),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Terminal);
}

#[test]
fn the_preview_closing_under_a_box_leaves_the_keyboard_in_the_box() {
    let (state, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Settings), at(Keyboard::Preview)),
        (Transition::ClosePreview, in_box()),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Stay);
    assert_eq!(state.open_box(), Some(&Kind::Settings));
}

#[test]
fn a_window_command_in_a_box_closes_it_and_runs_from_where_the_keyboard_returns() {
    for (from, to) in [
        (Keyboard::Grid, KeyboardTo::Terminal),
        (Keyboard::Sidebar, KeyboardTo::Sidebar),
    ] {
        let (state, outcome) = run(vec![
            (Transition::OpenBox(Kind::Palette), at(from)),
            (Transition::Command(Command::DistributeEvenly), in_box()),
        ]);
        assert_eq!(
            outcome,
            Outcome {
                keyboard: to,
                closed: vec![Kind::Palette]
            },
            "{from:?}"
        );
        assert_eq!(state.open_box(), None);
    }
}

#[test]
fn a_window_command_with_nothing_over_the_grid_leaves_the_keyboard_where_it_is() {
    let (_, outcome) = run(vec![(
        Transition::Command(Command::NewTerminal),
        at(Keyboard::Grid),
    )]);
    assert_eq!(outcome, Outcome::stay());
}

/// The state and outcome after `command` runs while the preview of `opener` has the keyboard,
/// or the part `keyboard` has it.
fn command_with_preview(
    command: Command,
    keyboard: Keyboard,
    opener: Opener,
) -> (State, Outcome<Kind>) {
    run(vec![
        (
            Transition::OpenPreview("file", opener),
            at(Keyboard::Sidebar),
        ),
        (Transition::Command(command), at(keyboard)),
    ])
}

#[test]
fn a_window_key_that_changes_the_arrangement_or_moves_the_keyboard_closes_the_preview_first() {
    for command in [
        Command::NewTerminal,
        Command::SplitSideBySide,
        Command::SplitOneAboveTheOther,
        Command::CloseTerminal,
        Command::ReopenClosedTerminal,
        Command::Swap(Direction::Left),
        Command::Resize(Direction::Right),
        Command::DistributeEvenly,
        Command::MinimizeTerminal,
        Command::ZoomTerminal,
        Command::RenameTerminal,
        Command::ShowFileTree,
        Command::ShowChangesList,
    ] {
        let (state, outcome) = command_with_preview(command, Keyboard::Preview, Opener::Terminal);
        assert_eq!(state.preview(), None, "{command:?}");
        assert_eq!(outcome.keyboard, KeyboardTo::Terminal, "{command:?}");
        let (state, outcome) = command_with_preview(command, Keyboard::Sidebar, Opener::Terminal);
        assert_eq!(state.preview(), None, "{command:?}");
        assert_eq!(
            outcome.keyboard,
            KeyboardTo::SidebarSelecting,
            "{command:?}"
        );
    }
}

#[test]
fn the_focus_keys_and_the_keys_that_keep_the_keyboard_in_the_preview_leave_it_open() {
    for command in [
        Command::Focus(Direction::Left),
        Command::Focus(Direction::Right),
        Command::CommandPalette,
        Command::FindFile,
        Command::SearchInFiles,
        Command::CopyPath,
        Command::OpenInEditor,
        Command::NewTerminalHere,
        Command::NewTerminalInFolder,
        Command::ShowInFileManager,
        Command::OpenWithDefaultApp,
        Command::OpenConfig,
        Command::Settings,
        Command::ChooseTheme,
        Command::ShowWelcome,
        Command::RestoreMinimized(0),
        Command::ToggleSidebar,
        Command::ShowIgnoredFiles,
        Command::CloseAllFolders,
        Command::IncreaseFontSize,
        Command::ToggleFullScreen,
    ] {
        let (state, outcome) = command_with_preview(command, Keyboard::Preview, Opener::Sidebar);
        assert_eq!(state.preview(), Some(&"file"), "{command:?}");
        assert_eq!(outcome.keyboard, KeyboardTo::Stay, "{command:?}");
    }
}

#[test]
fn the_sidebar_keys_that_give_a_terminal_the_keyboard_close_the_preview_and_run_from_the_sidebar() {
    for command in [
        Command::Focus(Direction::Right),
        Command::ToggleSidebar,
        Command::SidebarLeave,
    ] {
        let (state, outcome) = command_with_preview(command, Keyboard::Sidebar, Opener::FileSearch);
        assert_eq!(state.preview(), None, "{command:?}");
        assert_eq!(
            outcome.keyboard,
            KeyboardTo::SidebarSelecting,
            "{command:?}"
        );
    }
}

#[test]
fn the_focus_keys_that_do_nothing_in_the_sidebar_leave_the_preview_open() {
    for direction in [Direction::Left, Direction::Up, Direction::Down] {
        let command = Command::Focus(direction);
        let (state, _) = command_with_preview(command, Keyboard::Sidebar, Opener::Sidebar);
        assert_eq!(state.preview(), Some(&"file"), "{direction:?}");
    }
}

#[test]
fn a_focus_key_from_a_terminal_closes_the_preview_that_is_drawn_over_it() {
    let (state, outcome) = command_with_preview(
        Command::Focus(Direction::Up),
        Keyboard::Grid,
        Opener::Terminal,
    );
    assert_eq!(state.preview(), None);
    assert_eq!(outcome.keyboard, KeyboardTo::Terminal);
}

#[test]
fn a_window_command_in_a_box_from_the_preview_closes_the_preview_after_the_box() {
    let (state, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Preview)),
        (Transition::Command(Command::NewTerminal), in_box()),
    ]);
    assert_eq!(state, State::default());
    assert_eq!(
        outcome,
        Outcome {
            keyboard: KeyboardTo::SidebarSelecting,
            closed: vec![Kind::Palette]
        }
    );
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Preview)),
        (Transition::Command(Command::CopyPath), in_box()),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Preview);
}

#[test]
fn a_box_and_the_preview_keep_the_keyboard_when_a_terminal_leaves() {
    let kept = [
        vec![(Transition::OpenBox(Kind::Palette), at(Keyboard::Grid))],
        vec![(Transition::OpenBox(Kind::Palette), at(Keyboard::Sidebar))],
        vec![(
            Transition::OpenPreview("file", Opener::Terminal),
            at(Keyboard::Grid),
        )],
    ];
    for steps in kept {
        let (before, _) = run(steps.clone());
        let keyboard = if before.preview().is_some() {
            Keyboard::Preview
        } else {
            Keyboard::Grid
        };
        let (after, outcome) = before
            .clone()
            .apply(Transition::TerminalLeaves, at(keyboard));
        assert_eq!(outcome, Outcome::stay(), "{steps:?}");
        assert_eq!(after, before, "{steps:?}");
    }
}

#[test]
fn the_focused_terminal_gets_the_keyboard_when_another_terminal_leaves() {
    for keyboard in [Keyboard::Grid, Keyboard::Sidebar] {
        let (_, outcome) = run(vec![(Transition::TerminalLeaves, at(keyboard))]);
        assert_eq!(outcome.keyboard, KeyboardTo::Terminal, "{keyboard:?}");
    }
}

#[test]
fn a_terminal_that_takes_the_keyboard_closes_the_box_and_the_preview() {
    let (state, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            at(Keyboard::Sidebar),
        ),
        (Transition::OpenBox(Kind::Settings), at(Keyboard::Preview)),
        (Transition::TerminalTakesKeyboard, in_box()),
    ]);
    assert_eq!(state, State::default());
    assert_eq!(
        outcome,
        Outcome {
            keyboard: KeyboardTo::Terminal,
            closed: vec![Kind::Settings]
        }
    );
    let (_, outcome) = run(vec![(
        Transition::TerminalTakesKeyboard,
        at(Keyboard::Sidebar),
    )]);
    assert_eq!(outcome.keyboard, KeyboardTo::Terminal);
}

/// "Choose theme" in the settings sheet's place, with the sheet opened from the sidebar.
fn theme_picker_in_sheet() -> Vec<(Transition<Kind, &'static str>, KeyboardAt)> {
    vec![
        (Transition::OpenBox(Kind::Settings), at(Keyboard::Sidebar)),
        (Transition::OpenBoxInPlace(Kind::ThemePicker), in_box()),
    ]
}

#[test]
fn a_box_opened_in_place_of_another_gives_it_back_with_the_keyboard_when_it_closes() {
    let (state, outcome) = run(theme_picker_in_sheet());
    assert_eq!(outcome, Outcome::new(KeyboardTo::Box, Vec::new()));
    assert_eq!(state.open_box(), Some(&Kind::ThemePicker));
    assert!(state.is_in_place());
    let (state, outcome) = state.apply(Transition::CloseBox, in_box());
    assert_eq!(
        outcome,
        Outcome::new(KeyboardTo::Box, vec![Kind::ThemePicker])
    );
    assert_eq!(state.open_box(), Some(&Kind::Settings));
    assert!(!state.is_in_place());
    let (_, outcome) = state.apply(Transition::CloseBox, in_box());
    assert_eq!(
        outcome,
        Outcome::new(KeyboardTo::Sidebar, vec![Kind::Settings])
    );
}

#[test]
fn a_click_outside_a_box_opened_in_place_of_another_closes_both() {
    let (state, outcome) = run(theme_picker_in_sheet());
    let (state, outcome_of_click) = state.apply(Transition::ClickOutside, in_box());
    assert_eq!(outcome, Outcome::new(KeyboardTo::Box, Vec::new()));
    assert_eq!(state.open_box(), None);
    assert_eq!(
        outcome_of_click,
        Outcome::new(KeyboardTo::Sidebar, vec![Kind::ThemePicker, Kind::Settings])
    );
}

#[test]
fn every_other_way_of_closing_a_box_opened_in_place_of_another_closes_both() {
    for transition in [
        Transition::OpenBox(Kind::Palette),
        Transition::OpenPreview("file", Opener::FileSearch),
        Transition::Command(Command::NewTerminal),
        Transition::TerminalTakesKeyboard,
    ] {
        let mut steps = theme_picker_in_sheet();
        steps.push((transition.clone(), in_box()));
        let (state, outcome) = run(steps);
        assert_eq!(
            outcome.closed,
            vec![Kind::ThemePicker, Kind::Settings],
            "{transition:?}"
        );
        assert_ne!(state.open_box(), Some(&Kind::Settings), "{transition:?}");
    }
}

#[test]
fn a_box_opened_in_place_with_no_box_open_opens_as_any_box() {
    let (state, _) = run(vec![(
        Transition::OpenBoxInPlace(Kind::ThemePicker),
        at(Keyboard::Sidebar),
    )]);
    assert!(!state.is_in_place());
    let (_, outcome) = state.apply(Transition::CloseBox, in_box());
    assert_eq!(
        outcome,
        Outcome::new(KeyboardTo::Sidebar, vec![Kind::ThemePicker])
    );
}

#[test]
fn a_click_outside_a_box_gives_the_keyboard_back_as_esc_does() {
    let (_, outcome) = run(vec![
        (Transition::OpenBox(Kind::Palette), at(Keyboard::Sidebar)),
        (Transition::ClickOutside, in_box()),
    ]);
    assert_eq!(
        outcome,
        Outcome::new(KeyboardTo::Sidebar, vec![Kind::Palette])
    );
}

#[test]
fn beside_the_grid_no_command_closes_the_preview() {
    let (open, _) = State::default().apply(
        Transition::OpenPreview("file", Opener::FileSearch),
        beside(Keyboard::Grid),
    );
    for keyboard in [Keyboard::Grid, Keyboard::Sidebar, Keyboard::Preview] {
        for command in [
            Command::Focus(Direction::Right),
            Command::Focus(Direction::Left),
            Command::NewTerminal,
            Command::MinimizeTerminal,
            Command::ShowFileTree,
            Command::ToggleSidebar,
            Command::SidebarLeave,
        ] {
            let (state, outcome) = open
                .clone()
                .apply(Transition::Command(command), beside(keyboard));
            assert_eq!(
                state.preview(),
                Some(&"file"),
                "{command:?} from {keyboard:?}"
            );
            assert_eq!(outcome.keyboard, KeyboardTo::Stay, "{command:?}");
        }
    }
}

#[test]
fn beside_the_grid_a_terminal_that_takes_the_keyboard_leaves_the_preview_open() {
    let (state, _) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Terminal),
            beside(Keyboard::Grid),
        ),
        (
            Transition::OpenBox(Kind::Palette),
            beside(Keyboard::Preview),
        ),
        (Transition::TerminalTakesKeyboard, beside(Keyboard::Grid)),
    ]);
    assert_eq!(state.preview(), Some(&"file"));
    assert_eq!(state.open_box(), None);
}

#[test]
fn closing_the_preview_beside_the_grid_leaves_the_keyboard_in_a_terminal_or_the_sidebar() {
    for opener in [
        Opener::Sidebar,
        Opener::FileSearch,
        Opener::SearchInFiles,
        Opener::Terminal,
    ] {
        for keyboard in [Keyboard::Grid, Keyboard::Sidebar] {
            let (state, outcome) = run(vec![
                (
                    Transition::OpenPreview("file", opener),
                    beside(Keyboard::Sidebar),
                ),
                (Transition::ClosePreview, beside(keyboard)),
            ]);
            assert_eq!(state.preview(), None);
            assert_eq!(
                outcome.keyboard,
                KeyboardTo::Stay,
                "{opener:?} {keyboard:?}"
            );
        }
    }
}

#[test]
fn closing_the_preview_beside_the_grid_while_the_window_has_the_keyboard_gives_it_to_the_terminal()
{
    let window = KeyboardAt {
        window_has_it: true,
        ..beside(Keyboard::Grid)
    };
    for opener in [
        Opener::Sidebar,
        Opener::FileSearch,
        Opener::SearchInFiles,
        Opener::Terminal,
    ] {
        let (state, outcome) = run(vec![
            (
                Transition::OpenPreview("file", opener),
                beside(Keyboard::Sidebar),
            ),
            (Transition::ClosePreview, window),
        ]);
        assert_eq!(state.preview(), None);
        assert_eq!(outcome.keyboard, KeyboardTo::Terminal, "{opener:?}");
    }
}

#[test]
fn closing_the_preview_beside_the_grid_from_the_preview_gives_the_keyboard_back_as_over_it() {
    let (_, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Sidebar),
            beside(Keyboard::Sidebar),
        ),
        (Transition::ClosePreview, beside(Keyboard::Preview)),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::SidebarSelecting);
}

#[test]
fn a_preview_that_goes_over_the_grid_takes_the_keyboard_from_a_terminal() {
    let (state, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Terminal),
            beside(Keyboard::Grid),
        ),
        (Transition::PreviewGoesOverGrid, at(Keyboard::Grid)),
    ]);
    assert_eq!(state.preview(), Some(&"file"));
    assert_eq!(outcome.keyboard, KeyboardTo::Preview);
    for keyboard in [Keyboard::Sidebar, Keyboard::Preview] {
        let (_, outcome) = run(vec![
            (
                Transition::OpenPreview("file", Opener::Terminal),
                beside(Keyboard::Grid),
            ),
            (Transition::PreviewGoesOverGrid, at(keyboard)),
        ]);
        assert_eq!(outcome.keyboard, KeyboardTo::Stay, "{keyboard:?}");
    }
}

#[test]
fn a_box_from_a_terminal_gives_the_keyboard_to_a_preview_that_went_over_the_grid() {
    let (state, outcome) = run(vec![
        (
            Transition::OpenPreview("file", Opener::Terminal),
            beside(Keyboard::Grid),
        ),
        (Transition::OpenBox(Kind::Settings), beside(Keyboard::Grid)),
        (Transition::PreviewGoesOverGrid, in_box()),
    ]);
    assert_eq!(outcome.keyboard, KeyboardTo::Stay);
    let (_, outcome) = state.apply(Transition::CloseBox, in_box());
    assert_eq!(outcome.keyboard, KeyboardTo::Preview);
}

#[test]
fn without_a_preview_nothing_goes_over_the_grid() {
    let (_, outcome) = run(vec![(Transition::PreviewGoesOverGrid, at(Keyboard::Grid))]);
    assert_eq!(outcome.keyboard, KeyboardTo::Stay);
}
