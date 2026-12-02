//! Selecting text with the mouse and with select all, scrolling the scrollback, and clearing
//! it. This module is in the shell.

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::selection::Selection;
use alacritty_terminal::vte::ansi::{ClearMode, Handler};
use gpui::{Context, Pixels, Point, Window};

use super::TerminalView;
use crate::actions::{ClearScrollback, SelectAll};
use crate::character_cells::{self, SelectionPress, Side};

impl TerminalView {
    /// Starts, extends or clears the selection for a left press at `position`, relative to
    /// the top left corner of the text.
    pub(super) fn select_from(
        &mut self,
        position: Point<Pixels>,
        click_count: usize,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let (point, side) = self.point_at(position);
        let mut term = self.pty.term().lock();
        let press = character_cells::selection_press(term.selection.as_ref(), shift, click_count);
        match (press, term.selection.as_mut()) {
            (SelectionPress::Extend, Some(selection)) => selection.update(point, side),
            (SelectionPress::Anchor | SelectionPress::Extend, _) => {
                term.selection = None;
                self.click_anchor = Some((point, side));
            }
            (SelectionPress::Start(kind), _) => {
                term.selection = Some(Selection::new(kind, point, side));
                self.click_anchor = None;
            }
        }
        drop(term);
        cx.notify();
    }

    /// Extends the selection to the character cell under `position`.
    pub(super) fn mouse_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (point, side) = self.point_at(position);
        let mut term = self.pty.term().lock();
        if let Some((anchor, anchor_side)) = self.click_anchor.take() {
            term.selection = Some(Selection::new(
                character_cells::SelectionType::Simple,
                anchor,
                anchor_side,
            ));
        }
        if let Some(selection) = term.selection.as_mut() {
            selection.update(point, side);
        }
        drop(term);
        cx.notify();
    }

    /// Selects every line of the scrollback and the screen, as a triple click selects one.
    pub(super) fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let mut term = self.pty.term().lock();
        term.selection = Some(character_cells::all_lines(
            term.topmost_line(),
            term.bottommost_line(),
        ));
        drop(term);
        cx.notify();
    }

    /// The handler of the scroll command `A`, which scrolls the scrollback by `scroll`. The
    /// alternate screen has no scrollback, so there the command does nothing.
    pub(super) fn scroll_display<A>(
        scroll: Scroll,
    ) -> impl Fn(&mut Self, &A, &mut Window, &mut Context<Self>) {
        move |this, _, _, cx| {
            this.pty.term().lock().scroll_display(scroll);
            cx.notify();
        }
    }

    /// Drops the scrollback and the lines above the cursor. The terminal clears them itself,
    /// because a shell's clear screen pushes the screen into the scrollback. The shell gets
    /// nothing and prints nothing, so the search finds its query again here.
    pub(super) fn clear_scrollback(
        &mut self,
        _: &ClearScrollback,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut term = self.pty.term().lock();
        let cursor = term.grid().cursor.point;
        let lift = character_cells::lines_above_cursor(cursor.line, *term.mode());
        if lift > 0 {
            term.scroll_up(lift);
            term.goto(0, cursor.column.0);
        }
        term.clear_screen(ClearMode::Saved);
        drop(term);
        self.find_again();
        cx.notify();
    }

    /// The character cell under `position`, relative to the top left corner of the text, and
    /// the half of the character cell it is in.
    pub(super) fn point_at(&self, position: Point<Pixels>) -> (character_cells::Point, Side) {
        let display_offset = self.pty.term().lock().grid().display_offset();
        self.character_cell.point_at(
            f32::from(position.x),
            f32::from(position.y),
            self.size,
            display_offset,
        )
    }
}
