//! The sidebar's width, which a drag of its right edge sets (`docs/design.md`, Sidebar). This
//! module is in the pure core. The saved width counts characters, so it keeps its number of
//! characters when the font size changes.

/// The narrowest sidebar, in characters, unless the toolbar's labels need more.
const MIN_CHARACTERS: u16 = 20;

/// What the sidebar's width depends on, in pixels at the font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Room {
    /// The width of one character of the one font.
    pub(crate) character: f32,
    /// The default width.
    pub(crate) default: f32,
    /// Where the toolbar's two labels above the sidebar end while the number of changed files
    /// has one digit, from the window's left edge.
    pub(crate) labels: f32,
    /// The window's width.
    pub(crate) window: f32,
}

/// The width the sidebar shows when its saved width is `characters`, or the default with
/// `None`.
#[must_use]
pub(crate) fn shown(characters: Option<u16>, room: Room) -> f32 {
    let wanted = characters.map_or(room.default, |characters| {
        f32::from(characters) * room.character
    });
    wanted.max(room.narrowest()).min(room.widest())
}

/// The saved width, in whole characters, after a drag of the sidebar's edge to `x` pixels from
/// the window's left edge.
#[must_use]
pub(crate) fn dragged(x: f32, room: Room) -> u16 {
    let fewest = (room.narrowest() / room.character).ceil();
    let most = (room.widest() / room.character).floor();
    // Half the window wins over the least width, as in `shown`.
    (x / room.character).round().max(fewest).min(most) as u16
}

impl Room {
    /// The least width: 20 characters, or the width the toolbar's labels need. Half the window
    /// wins over it, so the labels reach over the grid when half the window is narrower than
    /// they need.
    fn narrowest(self) -> f32 {
        (f32::from(MIN_CHARACTERS) * self.character).max(self.labels)
    }

    /// The most width: half the window.
    fn widest(self) -> f32 {
        self.window / 2.
    }
}

#[cfg(test)]
mod tests;
