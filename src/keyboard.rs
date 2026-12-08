//! Where the keyboard goes in a window when a focus key or the sidebar moves it, from
//! `docs/design.md`, section "Keyboard". This module is in the pure core. `over_grid` decides
//! where it goes when a box over the grid or the preview opens or closes.

use crate::arrangement::Arrangement;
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
