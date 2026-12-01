//! Presses, moves and releases of the mouse in a terminal's text: reports to a program that
//! asked for them with its mouse modes, or the start of a selection. This module is in the
//! shell.

use alacritty_terminal::term::TermMode;
use gpui::{Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point};

use super::TerminalView;
use crate::keys::Modifiers;
use crate::mouse::{self, Follow, Held, Report, ReportKind};

impl TerminalView {
    /// Handles a press in the text, at `position` relative to its top left corner. Returns
    /// whether the press belongs to this terminal: a report to a program in mouse mode, or a
    /// left press that selects.
    pub(super) fn mouse_down(
        &mut self,
        position: Point<Pixels>,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(button) = mouse_button(event.button) else {
            return false;
        };
        let mode = *self.pty.term().lock().mode();
        let Some(press) = mouse::press(button, mode, event.modifiers.shift) else {
            return false;
        };
        self.press = Some(press);
        if press.reported {
            self.report(ReportKind::Press(button), position, event.modifiers, mode);
        } else {
            self.select_from(position, event, cx);
        }
        true
    }

    /// A move of the mouse over the text or, while a press in the text holds a button, anywhere
    /// in the window. `position` is relative to the top left corner of the text.
    pub(super) fn mouse_move(
        &mut self,
        position: Point<Pixels>,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        let mode = *self.pty.term().lock().mode();
        let held = match event.pressed_button {
            None => Held::Nothing,
            Some(MouseButton::Left) => Held::Left,
            Some(_) => Held::Other,
        };
        let follow = mouse::after_move(self.press, held, mode, event.modifiers.shift);
        self.follow(follow, position, event.modifiers, mode, cx);
    }

    /// Ends a press in the text: reports the release to the program or ends the selection.
    pub(super) fn mouse_up(
        &mut self,
        position: Point<Pixels>,
        event: &MouseUpEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(button) = mouse_button(event.button) else {
            return;
        };
        let follow = mouse::after_release(self.press, button);
        let mode = *self.pty.term().lock().mode();
        self.follow(follow, position, event.modifiers, mode, cx);
    }

    /// Carries out what a move or a release does.
    fn follow(
        &mut self,
        follow: Follow,
        position: Point<Pixels>,
        modifiers: gpui::Modifiers,
        mode: TermMode,
        cx: &mut Context<Self>,
    ) {
        match follow {
            Follow::Nothing => {}
            Follow::End { release } => {
                self.press = None;
                if let Some(button) = release {
                    self.report(ReportKind::Release(button), position, modifiers, mode);
                }
                self.reported_cell = None;
            }
            Follow::Report(kind) => self.report(kind, position, modifiers, mode),
            Follow::Select => self.mouse_drag(position, cx),
        }
    }

    /// Writes a mouse report for the cell at `position`, relative to the top left corner of
    /// the text. Motion within the cell of the last report is left out.
    pub(super) fn report(
        &mut self,
        kind: ReportKind,
        position: Point<Pixels>,
        modifiers: gpui::Modifiers,
        mode: TermMode,
    ) {
        // Reports count visible lines, so the scrollback offset stays out.
        let (point, _) =
            self.cell
                .point_at(f32::from(position.x), f32::from(position.y), self.size, 0);
        let cell = (point.column.0, point.line.0.max(0) as usize);
        if mouse::repeats_cell(kind, cell, self.reported_cell) {
            return;
        }
        self.reported_cell = Some(cell);
        let report = Report {
            kind,
            column: cell.0,
            line: cell.1,
            modifiers: Modifiers {
                control: modifiers.control,
                alt: modifiers.alt,
                shift: modifiers.shift,
                platform: modifiers.platform,
            },
        };
        if let Some(bytes) = mouse::encode(&report, mode) {
            self.pty.write(bytes);
        }
    }
}

fn mouse_button(button: MouseButton) -> Option<mouse::Button> {
    match button {
        MouseButton::Left => Some(mouse::Button::Left),
        MouseButton::Middle => Some(mouse::Button::Middle),
        MouseButton::Right => Some(mouse::Button::Right),
        MouseButton::Navigate(_) => None,
    }
}
