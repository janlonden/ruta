//! Where the keyboard goes in a window when a focus key or the sidebar moves it, from
//! `docs/design.md`, section "Keyboard". This module is in the pure core. `over_grid` decides
//! where it goes when a box over the window or the preview opens or closes.

use crate::arrangement::Arrangement;
use crate::grid::Direction;
use crate::preview::Place;
use crate::sidebar::View;

/// The part of a window that has the keyboard, or that gets it back when a box over the window
/// closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyboard {
    /// The focused terminal, or a box over the window that opened from it.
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
    Preview,
}

/// Where the focus key towards `direction` sends the keyboard, with `preview` the place where
/// the open preview shows. In a terminal it moves the focus to the neighbour. On the left edge
/// of the grid it goes to the shown sidebar, and on the right edge to the preview beside the
/// grid. In the sidebar only Focus right leaves it, because the sidebar lies left of the whole
/// grid, and in the preview beside the grid only Focus left, for the same reason. In the
/// preview over the window the focus keys do nothing.
pub(crate) fn focus_towards(
    keyboard: Keyboard,
    direction: Direction,
    arrangement: &Arrangement,
    sidebar_shown: bool,
    preview: Option<Place>,
) -> FocusMove {
    let beside = preview == Some(Place::Beside);
    match keyboard {
        Keyboard::Sidebar if direction == Direction::Right => FocusMove::FocusedTerminal,
        Keyboard::Preview if beside && direction == Direction::Left => FocusMove::FocusedTerminal,
        Keyboard::Sidebar | Keyboard::Preview => FocusMove::Stay,
        Keyboard::Grid => match arrangement.focus_towards(direction) {
            Some(moved) => FocusMove::Terminal(moved),
            None if direction == Direction::Left && sidebar_shown => FocusMove::Sidebar,
            None if direction == Direction::Right && beside => FocusMove::Preview,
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

/// Whether "Copy path", "Open in editor", "Show in file manager" and "Open with default app",
/// run with the keyboard in `from`, act on the sidebar's selected entry, with the preview shown
/// in `preview` or closed. Beside the grid the sidebar has the keyboard with the preview open
/// and its selection can lie on another entry, so they act on that entry. Over the grid they
/// act on the preview's file, which covers the grid (`docs/design.md`, Keyboard).
pub(crate) fn acts_on_selection(from: Keyboard, preview: Option<Place>) -> bool {
    match preview {
        None => true,
        Some(Place::Beside) => from == Keyboard::Sidebar,
        Some(Place::Over) => false,
    }
}

#[cfg(test)]
mod tests;
