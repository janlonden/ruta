//! The sidebar's width, which a drag of its right edge sets (`docs/design.md`, Sidebar). This
//! module is in the pure core.

use crate::dragged_width::Limits;

/// The narrowest sidebar, in characters, unless the buttons at the toolbar's left end need
/// more.
const MIN_CHARACTERS: u16 = 20;

/// What the sidebar's width depends on, in pixels at the font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Room {
    /// The width of one character of the one font.
    pub(crate) character: f32,
    /// The default width.
    pub(crate) default: f32,
    /// The space that the window buttons and the sidebar button take at the toolbar's left
    /// end, from the window's left edge.
    pub(crate) buttons: f32,
    /// The window's width.
    pub(crate) window: f32,
}

/// The width the sidebar shows when its saved width is `characters`, or the default with
/// `None`.
#[must_use]
pub(crate) fn shown(characters: Option<u16>, room: Room) -> f32 {
    room.limits().shown(characters)
}

/// The saved width, in whole characters, after a drag of the sidebar's edge to `x` pixels from
/// the window's left edge.
#[must_use]
pub(crate) fn dragged(x: f32, room: Room) -> u16 {
    room.limits().dragged(x)
}

/// The least width of the "Changes" segment of the sidebar's switch, whose two segments share
/// `room`: its whole width `changes` while the "Files" segment, `files` wide, leaves room for
/// it, and the rest when it doesn't. The least width of the sidebar doesn't follow the labels,
/// so there the label gives way and the switch holds both segments (`docs/design.md`, Sidebar).
#[must_use]
pub(crate) fn changes_segment_least(room: f32, files: f32, changes: f32) -> f32 {
    changes.min(room - files).max(0.)
}

impl Room {
    fn limits(self) -> Limits {
        Limits {
            character: self.character,
            default: self.default,
            least: self.narrowest(),
            most: self.widest(),
        }
    }

    /// The least width: 20 characters, or the space the buttons take. Half the window wins
    /// over it.
    fn narrowest(self) -> f32 {
        (f32::from(MIN_CHARACTERS) * self.character).max(self.buttons)
    }

    /// The most width: half the window.
    fn widest(self) -> f32 {
        self.window / 2.
    }
}

#[cfg(test)]
mod tests;
