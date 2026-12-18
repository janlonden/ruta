//! Presses, moves and releases of the mouse in a terminal's text, and the wheel. This module is
//! in the shell. `mouse::TextMouse` decides what each event does, and this module carries out
//! its step: a report to the program, the selection, the clipboard or the scrollback.

use alacritty_terminal::grid::Scroll;
use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent,
    Task, Window, px,
};

use super::{TerminalEvent, TerminalView};
use crate::keys::Modifiers;
use crate::mouse::{self, EDGE_SCROLL_INTERVAL, Held, Step};

/// The edge scroll of a drag that selects past the top or the bottom of the text: the
/// pointer's last position, relative to the top left corner of the text, and the timer that
/// scrolls while the pointer rests there.
pub(super) struct EdgeScroll {
    position: Point<Pixels>,
    _timer: Task<()>,
}

impl TerminalView {
    /// Handles a press in the text, at `position` relative to its top left corner. Returns
    /// whether the press belongs to this terminal, which a press of the left, middle or right
    /// button does.
    pub(super) fn mouse_down(
        &mut self,
        position: Point<Pixels>,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(button) = mouse_button(event.button) else {
            return false;
        };
        let modifiers = modifiers(event.modifiers);
        // A link opens also while a program has mouse mode on, and the program gets no report
        // of the press (`docs/design.md`, Mouse).
        if button == mouse::Button::Left && self.open_link(position, modifiers, cx) {
            return true;
        }
        let mode = *self.pty.term().lock().mode();
        let character_cell = self.character_cell_at(position);
        let (mouse, step) =
            self.mouse
                .down(button, event.click_count, character_cell, modifiers, mode);
        self.mouse = mouse;
        self.take_step(step, position, cx);
        true
    }

    /// A move of the mouse anywhere in the window, at `position` relative to the top left
    /// corner of the text. `hovered` tells whether the pointer is over the text. A link shows
    /// only in the terminal with the keyboard, because the first click on another only focuses.
    pub(super) fn pointer_moved(
        &mut self,
        position: Point<Pixels>,
        hovered: bool,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let over_text = (hovered && self.focus_handle.is_focused(window)).then_some(position);
        self.show_link(over_text, modifiers(event.modifiers), cx);
        if self.mouse.is_pressed() || hovered {
            self.mouse_move(position, event, cx);
        }
    }

    /// A move of the mouse over the text or, while a press in the text holds a button, anywhere
    /// in the window. `position` is relative to the top left corner of the text.
    fn mouse_move(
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
        let character_cell = self.character_cell_at(position);
        let (mouse, step) =
            self.mouse
                .moved(held, character_cell, modifiers(event.modifiers), mode);
        self.mouse = mouse;
        self.take_step(step, position, cx);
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
        let mode = *self.pty.term().lock().mode();
        let character_cell = self.character_cell_at(position);
        let (mouse, step) = self
            .mouse
            .up(button, character_cell, modifiers(event.modifiers), mode);
        self.mouse = mouse;
        self.take_step(step, position, cx);
    }

    /// Scrolls back or forward, or reports the wheel to a program in a mouse mode.
    pub(super) fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = px(self.character_cell.height);
        let delta = event.delta.pixel_delta(line_height).y / line_height;
        let mode = *self.pty.term().lock().mode();
        let position = event.position - self.text_origin;
        let character_cell = self.character_cell_at(position);
        let (mouse, step) =
            self.mouse
                .wheel(delta, character_cell, modifiers(event.modifiers), mode);
        self.mouse = mouse;
        self.take_step(step, position, cx);
    }

    /// Carries out what a mouse event in the text does, at `position` relative to the top
    /// left corner of the text.
    fn take_step(&mut self, step: Step, position: Point<Pixels>, cx: &mut Context<Self>) {
        match step {
            Step::Nothing => {}
            Step::Write(bytes) => self.pty.write(bytes),
            Step::Select { click_count, shift } => {
                self.select_from(position, click_count, shift, cx);
            }
            Step::Drag => {
                self.mouse_drag(position, cx);
                self.follow_edge(position, cx);
            }
            Step::CopySelection => self.copy_selection(cx),
            Step::OpenMenu => self.open_menu(position, cx),
            #[cfg(target_os = "linux")]
            Step::PastePrimary => self.paste_primary(cx),
            // Only Linux has a primary selection.
            #[cfg(not(target_os = "linux"))]
            Step::PastePrimary => {}
            Step::Scrollback { lines, drag } => {
                self.pty.term().lock().scroll_display(Scroll::Delta(lines));
                if drag {
                    self.mouse_drag(position, cx);
                }
                cx.notify();
            }
        }
    }

    /// Asks the window for the context menu of a right-click at `position`, relative to the
    /// top left corner of the text.
    fn open_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let link = self.menu_link_at(position);
        let selection = self
            .pty
            .term()
            .lock()
            .selection
            .as_ref()
            .is_some_and(|selection| !selection.is_empty());
        cx.emit(TerminalEvent::OpenMenu {
            position: position + self.text_origin,
            selection,
            link,
        });
    }

    /// Whether a press opens the context menu, which a right-click does also as the first click
    /// on a terminal that doesn't have the keyboard (`docs/design.md`, Mouse).
    pub(super) fn opens_menu(&self, event: &MouseDownEvent) -> bool {
        let mode = *self.pty.term().lock().mode();
        mouse_button(event.button)
            .is_some_and(|button| mouse::opens_menu(button, mode, event.modifiers.shift))
    }

    /// Starts the edge scroll when a drag that selects goes past the top or the bottom of the
    /// text, moves it to the pointer's new position, or stops it over the text.
    fn follow_edge(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.edge_scroll_lines(position) == 0 {
            self.edge_scroll = None;
            return;
        }
        if let Some(edge_scroll) = &mut self.edge_scroll {
            edge_scroll.position = position;
            return;
        }
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EDGE_SCROLL_INTERVAL).await;
                // The update fails only once the terminal is gone, and then nothing scrolls.
                let goes_on = this.update(cx, Self::step_edge_scroll).unwrap_or(false);
                if !goes_on {
                    break;
                }
            }
        });
        self.edge_scroll = Some(EdgeScroll {
            position,
            _timer: timer,
        });
    }

    /// One step of the edge scroll: scrolls and moves the selection end to the line at the
    /// edge. Returns whether the edge scroll goes on, which it doesn't once the button is up or
    /// the pointer is back over the text.
    fn step_edge_scroll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(position) = self.edge_scroll.as_ref().map(|edge| edge.position) else {
            return false;
        };
        let lines = self.edge_scroll_lines(position);
        if lines == 0 {
            self.edge_scroll = None;
            return false;
        }
        self.pty.term().lock().scroll_display(Scroll::Delta(lines));
        self.mouse_drag(position, cx);
        true
    }

    /// The lines that a step of the edge scroll moves with the pointer at `position`, as
    /// `mouse::TextMouse::edge_scroll` decides.
    fn edge_scroll_lines(&self, position: Point<Pixels>) -> i32 {
        let mode = *self.pty.term().lock().mode();
        let line_height = self.character_cell.height;
        let text_height = f32::from(self.size.1) * line_height;
        self.mouse
            .edge_scroll(f32::from(position.y), text_height, line_height, mode)
    }

    /// The visible character cell under `position`, relative to the top left corner of the text.
    /// Mouse reports count visible lines, so the scrollback offset stays out.
    fn character_cell_at(&self, position: Point<Pixels>) -> (usize, usize) {
        let (point, _) = self.character_cell.point_at(
            f32::from(position.x),
            f32::from(position.y),
            self.size,
            0,
        );
        (point.column.0, point.line.0.max(0) as usize)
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

/// The modifiers of a GPUI event as the core names them.
pub(crate) fn modifiers(modifiers: gpui::Modifiers) -> Modifiers {
    Modifiers {
        control: modifiers.control,
        alt: modifiers.alt,
        shift: modifiers.shift,
        platform: modifiers.platform,
    }
}
