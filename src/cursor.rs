//! The cursor of a terminal: the shape and blink that the config file sets, and the cursor that
//! shows when a program sets its own with DECSCUSR (`docs/design.md`, Terminal features). This
//! module is in the pure core.

use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle};

/// The cursor style that every terminal state starts with, and that `CSI 0 SP q` gives back.
/// DECSCUSR never sets a hollow block, so this style tells that no program set the cursor, and
/// the config file's cursor shows (`docs/design.md`, Terminal features).
pub(crate) const UNSET: CursorStyle = CursorStyle {
    shape: CursorShape::HollowBlock,
    blinking: false,
};

/// A shape of the cursor that the config file's `cursor.shape` names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shape {
    #[default]
    Block,
    Bar,
    Underline,
}

impl Shape {
    /// Every shape, in the order that a problem of the config file lists them.
    pub(crate) const ALL: [Shape; 3] = [Shape::Block, Shape::Bar, Shape::Underline];

    /// The shape that the config file writes as `name`.
    pub(crate) fn from_name(name: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|shape| shape.name() == name)
    }

    /// The value as the config file writes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Shape::Block => "block",
            Shape::Bar => "bar",
            Shape::Underline => "underline",
        }
    }
}

/// The cursor that the config file sets with `cursor.shape` and `cursor.blink`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cursor {
    pub(crate) shape: Shape,
    pub(crate) blink: bool,
}

impl From<Shape> for CursorShape {
    fn from(shape: Shape) -> CursorShape {
        match shape {
            Shape::Block => CursorShape::Block,
            Shape::Bar => CursorShape::Beam,
            Shape::Underline => CursorShape::Underline,
        }
    }
}

/// The cursor style that a program set, or `None` when the terminal state's `style` is the one
/// it started with. alacritty's `Term` also turns the blink of `UNSET` on and off for the
/// private mode 12, and that doesn't count as a program's cursor, because the `cnorm` of
/// xterm's terminfo turns it off each time a full-screen program such as less shows the cursor
/// again.
pub(crate) fn set_by_program(style: CursorStyle) -> Option<CursorStyle> {
    (style.shape != UNSET.shape).then_some(style)
}

/// The cursor that a terminal shows, from its state's `style` and the config file's `setting`.
/// A program's DECSCUSR wins over the config file until `CSI 0 SP q`.
pub(crate) fn shown(style: CursorStyle, setting: Cursor) -> CursorStyle {
    set_by_program(style).unwrap_or(CursorStyle {
        shape: setting.shape.into(),
        blinking: setting.blink,
    })
}

/// The shape that a terminal draws, from `renderable`, the shape of alacritty's renderable
/// cursor, which is `Hidden` while the program hides the cursor, and otherwise the shape of the
/// shown cursor.
pub(crate) fn drawn_shape(
    renderable: CursorShape,
    style: CursorStyle,
    setting: Cursor,
) -> CursorShape {
    match renderable {
        CursorShape::Hidden => CursorShape::Hidden,
        CursorShape::Block
        | CursorShape::Underline
        | CursorShape::Beam
        | CursorShape::HollowBlock => shown(style, setting).shape,
    }
}

/// Whether the cursor of a terminal blinks: only while the terminal has the keyboard, because a
/// terminal without it draws an outlined character cell.
pub(crate) fn blinks(focused: bool, style: CursorStyle, setting: Cursor) -> bool {
    focused && shown(style, setting).blinking
}

#[cfg(test)]
mod tests;
