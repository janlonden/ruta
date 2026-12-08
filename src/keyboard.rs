//! Where the keyboard goes in a window when a focus key, the preview or the sidebar moves it,
//! from `docs/design.md`, section "Keyboard". This module is in the pure core.

use crate::arrangement::Arrangement;
use crate::command::Command;
use crate::grid::Direction;
use crate::sidebar::View;

/// The part of a window that has the keyboard, or that gets it back when a box over the grid
/// closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyboard {
    /// The focused terminal, or a box over the grid that opened from it.
    Grid,
    Sidebar,
    /// The preview or its read-only editor.
    Preview,
}

/// Where a focus key sends the keyboard.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FocusMove {
    Stay,
    /// The keyboard goes to the focused terminal, which stays the same.
    FocusedTerminal,
    /// The keyboard goes to the focused terminal of this arrangement.
    Terminal(Arrangement),
    Sidebar,
}

/// What opened the preview: a list, or a path in a terminal's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opener {
    Sidebar,
    FileSearch,
    SearchInFiles,
    Terminal,
}

/// Where the focus key towards `direction` sends the keyboard. In a terminal it moves the
/// focus to the neighbour, and on the left edge of the grid it goes to the shown sidebar. In
/// the sidebar only Focus right leaves it, because the sidebar lies left of the whole grid.
/// In the preview the focus keys do nothing.
pub(crate) fn focus_towards(
    keyboard: Keyboard,
    direction: Direction,
    arrangement: &Arrangement,
    sidebar_shown: bool,
) -> FocusMove {
    match keyboard {
        Keyboard::Sidebar if direction == Direction::Right => FocusMove::FocusedTerminal,
        Keyboard::Sidebar | Keyboard::Preview => FocusMove::Stay,
        Keyboard::Grid => match arrangement.focus_towards(direction) {
            Some(moved) => FocusMove::Terminal(moved),
            None if direction == Direction::Left && sidebar_shown => FocusMove::Sidebar,
            None => FocusMove::Stay,
        },
    }
}

/// Whether the sidebar has the keyboard after the preview closes: the sidebar has it already,
/// or the preview opened from it and the sidebar is still shown. Otherwise the focused
/// terminal gets it. A command that closes the preview from the sidebar then runs from the
/// sidebar.
pub(crate) fn preview_returns_to_sidebar(
    keyboard: Keyboard,
    sidebar_shown: bool,
    opener: Opener,
) -> bool {
    match (keyboard, opener) {
        (
            Keyboard::Sidebar,
            Opener::Sidebar | Opener::FileSearch | Opener::SearchInFiles | Opener::Terminal,
        ) => true,
        (Keyboard::Grid | Keyboard::Preview, Opener::Sidebar) => sidebar_shown,
        (
            Keyboard::Grid | Keyboard::Preview,
            Opener::FileSearch | Opener::SearchInFiles | Opener::Terminal,
        ) => false,
    }
}

/// Where the keyboard goes when the palette, the file search, the context menu or the rename
/// field closes. It goes back to `was`, where it was when the box opened, unless that part
/// closed in the meantime, and then to the focused terminal.
pub(crate) fn back_to(was: Keyboard, sidebar_shown: bool, preview_open: bool) -> Keyboard {
    match was {
        Keyboard::Sidebar if sidebar_shown => Keyboard::Sidebar,
        Keyboard::Preview if preview_open => Keyboard::Preview,
        Keyboard::Grid | Keyboard::Sidebar | Keyboard::Preview => Keyboard::Grid,
    }
}

/// Whether a command closes an open preview before it runs, with `keyboard` where the
/// keyboard is. A command that changes the arrangement or moves the keyboard to a terminal or
/// the sidebar closes it, because the preview covers the grid and would stay drawn without
/// the keyboard. While the sidebar has the keyboard, Focus right, hiding the sidebar and
/// leaving the sidebar give it to a terminal, so they close the preview too. The focus keys do nothing in the
/// preview, and the other commands act on the preview's file, open a box that returns to it,
/// or leave the keyboard where it is (`docs/design.md`, Keyboard). "Open in editor", "New
/// terminal here", "New terminal in folder…" and "Open the config file" close the preview
/// once their terminal opens: the first two act on the preview's file, and a cancelled folder
/// dialog opens nothing. A restore closes it in
/// `RutaWindow::restore`, which every way of restoring goes through.
pub(crate) fn closes_preview(command: Command, keyboard: Keyboard) -> bool {
    match command {
        Command::Focus(direction) => match keyboard {
            Keyboard::Sidebar => direction == Direction::Right,
            // A terminal has the keyboard while the preview is drawn, so any move ends that.
            Keyboard::Grid => true,
            Keyboard::Preview => false,
        },
        Command::ToggleSidebar => keyboard == Keyboard::Sidebar,
        Command::NewTerminal
        | Command::SplitSideBySide
        | Command::SplitOneAboveTheOther
        | Command::CloseTerminal
        | Command::ReopenClosedTerminal
        | Command::Swap(_)
        | Command::Resize(_)
        | Command::DistributeEvenly
        | Command::MinimizeTerminal
        | Command::ZoomTerminal
        | Command::RenameTerminal
        | Command::ShowFileTree
        | Command::ShowChangesList
        // The sidebar's own key, so the sidebar has the keyboard when it runs.
        | Command::SidebarLeave => true,
        Command::CommandPalette
        | Command::IncreaseFontSize
        | Command::DecreaseFontSize
        | Command::ResetFontSize
        | Command::SwitchLightAndDark
        | Command::FollowSystemAppearance
        | Command::ToggleFullScreen
        | Command::Settings
        | Command::ChooseTheme
        | Command::ShowWelcome
        | Command::OpenConfig
        | Command::NewTerminalInFolder
        | Command::RestoreMinimized(_)
        | Command::Copy
        | Command::Paste
        | Command::SelectAll
        | Command::Find
        | Command::ClearScrollback
        | Command::ScrollPageUp
        | Command::ScrollPageDown
        | Command::ScrollToTop
        | Command::ScrollToBottom
        | Command::NewWindow
        | Command::About
        | Command::Quit
        | Command::EndAllAndQuit
        | Command::ShowIgnoredFiles
        | Command::CloseAllFolders
        | Command::FindFile
        | Command::SearchInFiles
        | Command::CopyPath
        | Command::OpenInEditor
        | Command::NewTerminalHere
        | Command::ShowInFileManager
        | Command::OpenWithDefaultApp
        | Command::SidebarSelectNext
        | Command::SidebarSelectPrevious
        | Command::SidebarOpenFolder
        | Command::SidebarCloseFolder
        | Command::SidebarOpenEntry
        | Command::PaletteSelectNext
        | Command::PaletteSelectPrevious
        | Command::PaletteRun
        | Command::PaletteDismiss
        | Command::PaletteOtherAppearance
        | Command::ClosePreview
        | Command::ToggleMarkdownSource
        | Command::ToggleSideBySideDiff => false,
    }
}

/// Whether the keyboard stays where it is when a terminal leaves the grid, because a box over
/// the grid or the preview has it. Both are drawn over the grid, so they keep it until they
/// close. Otherwise the focused terminal gets it.
pub(crate) fn keeps_keyboard_when_terminal_leaves(keyboard: Keyboard, box_open: bool) -> bool {
    box_open || keyboard == Keyboard::Preview
}

/// Whether the keyboard must leave the sidebar, because the sidebar that has it is hidden.
pub(crate) fn leaves_hidden_sidebar(keyboard: Keyboard, sidebar_shown: bool) -> bool {
    keyboard == Keyboard::Sidebar && !sidebar_shown
}

/// Whether the sidebar's view `wanted` has the keyboard already: the sidebar has it and
/// shows `wanted`.
pub(crate) fn view_has_keyboard(keyboard: Keyboard, current: View, wanted: View) -> bool {
    keyboard == Keyboard::Sidebar && current == wanted
}

#[cfg(test)]
mod tests;
