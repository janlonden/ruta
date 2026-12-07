//! The line that a path link names, which the preview marks in its text and scrolls to
//! (`docs/design.md`, Look). This module is in the shell. GPUI Kit's editor draws the mark.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, Styled, canvas, point, px};
use gpui_kit::component::input::{EditorState, LineDecoration, LineDecorationProvider, RopeExt};

use crate::links::Position;
use crate::look;
use crate::preview;

/// The line that the preview opened at, and its row in the editor's text (`docs/design.md`,
/// Look).
pub(super) struct Mark {
    at: Position,
    /// The marked row, counted from 0, which the editor's line decoration reads every frame.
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
        editor.create_line_decorations_collection(Rc::new(MarkedRow(self.row.clone())), cx);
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
    /// out the text. Its prepaint runs before the editor's, which applies the scroll in the
    /// same frame.
    pub(super) fn scroller(&self, editor: &Entity<EditorState>) -> impl IntoElement + use<> {
        let (editor, row, scrolls) = (editor.clone(), self.row.clone(), self.scrolls.clone());
        canvas(
            move |_, _, cx| {
                if !scrolls.get() {
                    return;
                }
                let state = editor.read(cx);
                let (Some(line_height), Some(body)) = (state.line_height(), state.text_bounds())
                else {
                    return;
                };
                let display_row = state.display_map().buffer_line_to_display_row(row.get());
                let row_top = display_row as f32 * f32::from(line_height);
                let y = preview::marked_row_scroll(row_top, f32::from(body.size.height));
                scrolls.set(false);
                editor.update(cx, |editor, cx| {
                    editor.set_scroll_offset(point(px(0.), px(y)), cx);
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
    }
}

/// The background of the marked row: a selected entry's on the sheet (`docs/design.md`, Look).
struct MarkedRow(Rc<Cell<usize>>);

impl LineDecorationProvider for MarkedRow {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let row = self.0.get();
        if !rows.contains(&row) {
            return Vec::new();
        }
        let theme = look::theme(cx);
        vec![
            LineDecoration::new(row)
                .with_background(look::selection(theme, theme.terminal_background)),
        ]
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
        Some(MarkedLine {
            line: row + 1,
            place: (bounds.top() - body.top()) / body.size.height,
        })
    }
}
