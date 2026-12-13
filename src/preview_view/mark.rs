//! The line that a path link names, which the preview marks in its text and scrolls to
//! (`docs/design.md`, Look). This module is in the shell. The preview draws the mark's gray
//! under GPUI Kit's editor.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, ContentMask, Context, Entity, IntoElement, Styled, canvas, fill, point, px};
use gpui_kit::component::input::{EditorState, RopeExt};

use crate::kit;
use crate::look;
use crate::position::Position;
use crate::preview;

/// The line that the preview opened at, and its row in the editor's text (`docs/design.md`,
/// Look).
pub(super) struct Mark {
    at: Position,
    /// The marked row, counted from 0, which the gray under the editor reads every frame.
    row: Rc<Cell<usize>>,
    /// Whether the editor has yet to scroll the row into its place, which it can only once it
    /// has laid out its text.
    scrolls: Rc<Cell<bool>>,
}

impl Mark {
    pub(super) fn new(at: Position) -> Mark {
        Mark {
            at,
            row: Rc::default(),
            scrolls: Rc::default(),
        }
    }

    /// The line and the column that the link named.
    pub(super) fn at(&self) -> Position {
        self.at
    }

    /// Marks the row of `text` in a new `editor`, and has the preview scroll to it.
    pub(super) fn show_in(
        &self,
        editor: &mut EditorState,
        text: &str,
        cx: &mut Context<EditorState>,
    ) {
        self.place_cursor(editor, text, cx);
        self.scrolls.set(true);
    }

    /// Puts the cursor at the start of the marked row of `text`, so Kit draws the row's number
    /// in the text color, as for the current line. It doesn't take the keyboard, as
    /// `set_cursor_position` would.
    pub(super) fn place_cursor(
        &self,
        editor: &mut EditorState,
        text: &str,
        cx: &mut Context<EditorState>,
    ) {
        let row = preview::marked_row(text, self.at.line);
        self.row.set(row);
        let start = editor.text().line_start_offset(row);
        editor.set_selected_range(start..start, cx);
    }

    /// An element that scrolls `editor` so the marked row sits in its place, once Kit has laid
    /// out the text. The editor applies the scroll in the same frame.
    pub(super) fn scroller(&self, editor: &Entity<EditorState>) -> impl IntoElement + use<> {
        let (editor, row, scrolls) = (editor.clone(), self.row.clone(), self.scrolls.clone());
        kit::scroll_after_layout(move |_, cx| {
            if !scrolls.get() {
                return;
            }
            let state = editor.read(cx);
            let (Some(line_height), Some(body)) = (state.line_height(), state.text_bounds()) else {
                // Kit hasn't laid out the text yet. Nothing else may draw the preview again
                // soon, and until a frame comes the body shows Kit's own scroll to the cursor.
                // A notify within the frame draws nothing, so it waits for the frame's end.
                let editor = editor.clone();
                cx.defer(move |cx| editor.update(cx, |_, cx| cx.notify()));
                return;
            };
            let display_row = state.display_map().buffer_line_to_display_row(row.get());
            let row_top = display_row as f32 * f32::from(line_height);
            let y = preview::marked_row_scroll(row_top, f32::from(body.size.height));
            scrolls.set(false);
            editor.update(cx, |editor, cx| {
                editor.set_scroll_offset(point(px(0.), px(y)), cx);
            });
        })
    }

    /// An element that draws the gray of the marked row under `editor`: a selected entry's
    /// background on the sheet, from `look::MARKED_ROW_LEAD` before the line's text to the editor's
    /// right edge, with the corner of an entry at both ends (`docs/design.md`, Look). Kit's
    /// own band of a row starts at the editor's left edge, across the line number. It paints
    /// after every element has prepainted, so it reads the editor's layout of this frame, and
    /// before the editor paints, so the text lies over it.
    ///
    /// The element fills the body, as the editor does. Kit cuts the text at the editor's edges
    /// and lays it out inside a padding, so the band is cut at the element's edges, which are
    /// the editor's, and not at the text's layout (`text_bounds`). Kit's search bar takes the
    /// top of the editor, and its background covers the band.
    pub(super) fn band(&self, editor: &Entity<EditorState>) -> impl IntoElement + use<> {
        let (editor, row) = (editor.clone(), self.row.clone());
        canvas(
            |_, _, _| {},
            move |body, (), window, cx| {
                let state = editor.read(cx);
                let start = state.text().line_start_offset(row.get());
                let (Some(line), Some(text)) = (
                    state.row_bounds(row.get()),
                    state.range_to_bounds(&(start..start)),
                ) else {
                    return;
                };
                let left = text.left() - px(look::MARKED_ROW_LEAD);
                let band = Bounds::from_corners(point(left, line.top()), line.bottom_right());
                let theme = look::theme(cx);
                let gray = look::selection(theme, theme.terminal_background);
                window.with_content_mask(Some(ContentMask { bounds: body }), |window| {
                    window.paint_quad(fill(band, gray).corner_radii(px(look::ENTRY_CORNER_RADIUS)));
                });
            },
        )
        .absolute()
        .size_full()
    }
}

/// The line that the preview marks, as a test reads it.
#[cfg(all(test, unix))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MarkedLine {
    /// The line, counted from 1.
    pub(crate) line: usize,
    /// How far down the body the line's top sits, as a share of the body's height.
    pub(crate) place: f32,
    /// The window's x where the line's text starts, before its indent.
    pub(crate) text_x: f32,
    /// The window's x where the line's first glyph that isn't a space or a tab starts.
    pub(crate) glyph_x: f32,
    /// The window's y of the line's top and bottom.
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    /// The window's y where GPUI Kit lays out the editor's text, below the editor's padding.
    pub(crate) text_top: f32,
}

#[cfg(all(test, unix))]
impl Mark {
    /// The line that `editor` marks, when it shows the mark: the row's background, and the
    /// cursor at its start, which gives its number the text color. `None` while the row isn't
    /// laid out.
    pub(super) fn shown_in(&self, editor: &EditorState) -> Option<MarkedLine> {
        let row = self.row.get();
        if editor.cursor_position().line as usize != row {
            return None;
        }
        let body = editor.text_bounds()?;
        let bounds = editor.row_bounds(row)?;
        let start = editor.text().line_start_offset(row);
        let indent: usize = editor
            .text()
            .slice_line(row)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .map(char::len_utf8)
            .sum();
        let x = |offset: usize| {
            editor
                .range_to_bounds(&(offset..offset))
                .map(|bounds| f32::from(bounds.left()))
        };
        Some(MarkedLine {
            line: row + 1,
            place: (bounds.top() - body.top()) / body.size.height,
            text_x: x(start)?,
            glyph_x: x(start + indent)?,
            top: f32::from(bounds.top()),
            bottom: f32::from(bounds.bottom()),
            text_top: f32::from(body.top()),
        })
    }
}
