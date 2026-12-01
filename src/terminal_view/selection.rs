//! Selecting text with the mouse and with select all, scrolling back with the wheel, and
//! clearing the scrollback. This module is in the shell.

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::selection::Selection;
use alacritty_terminal::vte::ansi::{ClearMode, Handler};
use gpui::{Context, MouseDownEvent, Pixels, Point, ScrollEvent, Window, px};

use super::TerminalView;
use crate::actions::{ClearScrollback, SelectAll};
use crate::cells::{self, SelectionPress, Side};
use crate::keys;
use crate::mouse::{self, Wheel};

impl TerminalView {
    /// Scrolls back or forward, or reports the wheel to a program in a mouse mode.
    pub(super) fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = px(self.cell.height);
        let delta = event.delta.pixel_delta(line_height).y / line_height;
        let mode = *self.pty.term().lock().mode();
        let (remainder, wheel) =
            mouse::wheel(self.scroll_remainder, delta, mode, event.modifiers.shift);
        self.scroll_remainder = remainder;
        match wheel {
            Wheel::Nothing => {}
            Wheel::Report { kind, count } => {
                let position = event.position - self.text_origin;
                for _ in 0..count {
                    self.report(kind, position, event.modifiers, mode);
                }
            }
            Wheel::Arrows(lines) => self.pty.write(keys::wheel_arrows(lines, mode)),
            Wheel::Scrollback(lines) => {
                self.pty.term().lock().scroll_display(Scroll::Delta(lines));
                cx.notify();
            }
        }
    }

    /// Starts, extends or clears the selection for a left press at `position`, relative to
    /// the top left corner of the text.
    pub(super) fn select_from(
        &mut self,
        position: Point<Pixels>,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let (point, side) = self.point_at(position);
        let mut term = self.pty.term().lock();
        let press = cells::selection_press(
            term.selection.as_ref(),
            event.modifiers.shift,
            event.click_count,
        );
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

    /// Extends the selection to the cell under `position`.
    pub(super) fn mouse_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (point, side) = self.point_at(position);
        let mut term = self.pty.term().lock();
        if let Some((anchor, anchor_side)) = self.click_anchor.take() {
            term.selection = Some(Selection::new(
                cells::SelectionType::Simple,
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
        term.selection = Some(cells::all_lines(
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
    /// because a shell's clear screen pushes the screen into the scrollback.
    pub(super) fn clear_scrollback(
        &mut self,
        _: &ClearScrollback,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut term = self.pty.term().lock();
        let cursor = term.grid().cursor.point;
        let lift = cells::lines_above_cursor(cursor.line, *term.mode());
        if lift > 0 {
            term.scroll_up(lift);
            term.goto(0, cursor.column.0);
        }
        term.clear_screen(ClearMode::Saved);
        drop(term);
        cx.notify();
    }

    /// The cell under a window position, and the half of the cell it is in.
    pub(super) fn point_at(&self, position: Point<Pixels>) -> (cells::Point, Side) {
        let display_offset = self.pty.term().lock().grid().display_offset();
        self.cell.point_at(
            f32::from(position.x),
            f32::from(position.y),
            self.size,
            display_offset,
        )
    }
}
