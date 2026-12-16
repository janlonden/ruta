//! The sidebar's right edge in a window, which a drag moves and a double click resets, from
//! `docs/design.md`, sections "Sidebar" and "Mouse". This module is in the shell:
//! `sidebar_width` decides the width, and this file measures the window and hands it GPUI's
//! events.

use gpui::{
    App, Context, CursorStyle, FontWeight, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Window, canvas, prelude::*, px,
};

use super::sidebar::FILES_LABEL;
use super::{RutaWindow, toolbar};
use crate::look::{self, BAR_ITEM_GAP, BAR_PART_PADDING, EDGE_REACH, SIDEBAR_WIDTH, TEXT_WEIGHT};
use crate::settings;
use crate::sidebar::SHORTEST_CHANGES_LABEL;
use crate::sidebar_width::{self, Room};

/// A drag of the sidebar's edge while the button is down.
#[derive(Clone, Copy)]
pub(super) struct SidebarDrag {
    /// How far right of the edge the press went down, so the edge keeps that distance to the
    /// pointer.
    offset: f32,
    /// The width the drag has set so far, in characters. It is the saved width until the
    /// pointer moves.
    width: Option<u16>,
}

impl RutaWindow {
    /// Where the toolbar's two labels above the sidebar end with their part's padding, from the
    /// window's left edge.
    pub(super) fn sidebar_labels_end(&self, window: &Window, cx: &App) -> f32 {
        let labels = self.sidebar_labels(cx);
        labels_end(
            labels
                .each_ref()
                .map(|label| (&*label.text, label.weight())),
            window,
            cx,
        )
    }

    /// The saved width, or the width of the drag while the edge is dragged.
    fn wanted_sidebar_width(&self, cx: &App) -> Option<u16> {
        match self.sidebar_drag {
            Some(drag) => drag.width,
            None => settings::sidebar_width(cx),
        }
    }

    /// The width the sidebar shows, and the width the toolbar keeps for the labels above it,
    /// which is wider when the labels reach past the sidebar's edge.
    pub(super) fn sidebar_widths(&self, window: &Window, cx: &App) -> (f32, f32) {
        let room = sidebar_room(window, cx);
        let width = sidebar_width::shown(self.wanted_sidebar_width(cx), room);
        (width, width.max(self.sidebar_labels_end(window, cx)))
    }

    /// An element over the sidebar's right edge that grabs it, with the resize cursor over it.
    /// It is the last child of the row of the sidebar and the grid, so it lies over the
    /// outermost pixels of the terminals beside the edge.
    pub(super) fn render_sidebar_edge(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let dragging = self.sidebar_drag.is_some();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::BlockMouse),
            move |_, hitbox, window, _| {
                window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
                if dragging {
                    window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                }
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if !phase.bubble()
                            || event.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        let x = f32::from(event.position.x);
                        if event.click_count == 2 {
                            settings::set_sidebar_width(None, cx);
                        } else {
                            this.update(cx, |this, cx| this.press_sidebar_edge(x - width, cx));
                        }
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() || this.read(cx).sidebar_drag.is_none() {
                            return;
                        }
                        let x = f32::from(event.position.x);
                        // A move with no button down means the release went elsewhere.
                        this.update(cx, |this, cx| match event.pressed_button {
                            Some(_) => this.drag_sidebar_edge(x, window, cx),
                            None => this.end_sidebar_drag(cx),
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && this.read(cx).sidebar_drag.is_some() {
                        this.update(cx, Self::end_sidebar_drag);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(width - EDGE_REACH))
        .w(px(2. * EDGE_REACH))
    }

    /// Starts a drag of the edge from a press `offset` pixels right of it. The shells keep
    /// their sizes until the drag ends.
    fn press_sidebar_edge(&mut self, offset: f32, cx: &mut Context<Self>) {
        self.sidebar_drag = Some(SidebarDrag {
            offset,
            width: settings::sidebar_width(cx),
        });
        self.hold_terminal_sizes(true, cx);
        cx.notify();
    }

    /// Follows the pointer at `x` in window coordinates.
    fn drag_sidebar_edge(&mut self, x: f32, window: &Window, cx: &mut Context<Self>) {
        let Some(drag) = self.sidebar_drag else {
            return;
        };
        let width = sidebar_width::dragged(x - drag.offset, sidebar_room(window, cx));
        if drag.width == Some(width) {
            return;
        }
        self.sidebar_drag = Some(SidebarDrag {
            width: Some(width),
            ..drag
        });
        cx.notify();
    }

    /// Ends a drag of the edge: every window gets the new width, and the shells their sizes.
    fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.sidebar_drag.take() else {
            return;
        };
        self.hold_terminal_sizes(false, cx);
        settings::set_sidebar_width(drag.width, cx);
        cx.notify();
    }

    fn hold_terminal_sizes(&self, held: bool, cx: &mut Context<Self>) {
        for terminal in self.terminals.values() {
            terminal
                .view
                .update(cx, |view, cx| view.hold_size(held, cx));
        }
    }
}

/// What the sidebar's width depends on in this window.
fn sidebar_room(window: &Window, cx: &App) -> Room {
    Room {
        character: f32::from(look::character_width(window, cx)),
        default: look::scaled(SIDEBAR_WIDTH, cx),
        labels: least_labels_end(window, cx),
        window: f32::from(window.viewport_size().width),
    }
}

/// Where the labels end while the number of changed files has one digit. The least width comes
/// from this and not from the labels as drawn, because the sidebar's edge and the terminals
/// would move each time the number gets or loses a digit.
fn least_labels_end(window: &Window, cx: &App) -> f32 {
    labels_end(
        [FILES_LABEL, SHORTEST_CHANGES_LABEL].map(|text| (text, TEXT_WEIGHT)),
        window,
        cx,
    )
}

/// Where two labels of these texts and weights end with their part's padding, from the window's
/// left edge.
fn labels_end(labels: [(&str, FontWeight); 2], window: &Window, cx: &App) -> f32 {
    // Where the labels set the sidebar's width, the sum of their exact widths ended the
    // sidebar up to a pixel per label left of the drawn labels, and the folder started
    // that much closer to them.
    let labels: f32 = labels
        .iter()
        .map(|(text, weight)| look::text_box_width(text, *weight, window, cx))
        .sum();
    toolbar::inset(window) + labels + BAR_ITEM_GAP + BAR_PART_PADDING
}

#[cfg(test)]
pub(super) mod tests;
