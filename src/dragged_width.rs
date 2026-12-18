//! A width that a drag of an edge sets in whole characters, between a least and a most width:
//! the sidebar's and that of the preview beside the grid (`docs/design.md`, Sidebar and Look).
//! This module is in the pure core. The saved width counts characters, so it keeps its number
//! of characters when the font size changes.

/// The widths that a width set by a drag shows between, in pixels at the font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Limits {
    /// The width of one character of the one font.
    pub(crate) character: f32,
    /// The width without a saved width.
    pub(crate) default: f32,
    pub(crate) least: f32,
    /// The most width, which wins over the least.
    pub(crate) most: f32,
}

impl Limits {
    /// The width shown for a saved width of `characters`, or the default with `None`.
    #[must_use]
    pub(crate) fn shown(self, characters: Option<u16>) -> f32 {
        let wanted = characters.map_or(self.default, |characters| {
            f32::from(characters) * self.character
        });
        wanted.max(self.least).min(self.most)
    }

    /// The saved width, in whole characters, after a drag that makes the width `width` pixels.
    #[must_use]
    pub(crate) fn dragged(self, width: f32) -> u16 {
        let fewest = (self.least / self.character).ceil();
        let most = (self.most / self.character).floor();
        // The most wins over the least, as in `shown`.
        (width / self.character).round().max(fewest).min(most) as u16
    }
}
