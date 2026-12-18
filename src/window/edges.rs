//! The edges that a drag moves and a double click resets: the sidebar's right edge and the left
//! edge of the preview beside the grid, from `docs/design.md`, sections "Sidebar", "Mouse" and
//! "Look". This module is in the shell: `sidebar_width` and `preview::PanelRoom` decide the
//! widths, and this file measures the window and hands it GPUI's events.

use gpui::{
    App, Context, CursorStyle, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Window, canvas, prelude::*, px,
};

use super::{RutaWindow, toolbar};
use crate::look::{self, BOX_SPACING, EDGE_REACH, GAP, SIDEBAR_WIDTH};
use crate::preview::PanelRoom;
use crate::settings;
use crate::sidebar_width::{self, Room};

/// An edge that a drag moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Edge {
    /// The sidebar's right edge.
    Sidebar,
    /// The left edge of the preview beside the grid. It lies in the middle of the space between
    /// the terminals and the panel, as the edge between two terminals does.
    Panel,
}

/// A drag of an edge while the button is down.
#[derive(Clone, Copy)]
pub(super) struct EdgeDrag {
    edge: Edge,
    /// How far right of the edge the press went down, so the edge keeps that distance to the
    /// pointer.
    offset: f32,
    /// The width the drag has set so far, in characters. It is the saved width until the
    /// pointer moves.
    width: Option<u16>,
}

impl RutaWindow {
    /// The saved width of `edge`, or the width of the drag while that edge is dragged.
    fn wanted_width(&self, edge: Edge, cx: &App) -> Option<u16> {
        match self.edge_drag {
            Some(drag) if drag.edge == edge => drag.width,
            Some(_) | None => saved_width(edge, cx),
        }
    }

    /// Whether `edge` is dragged.
    pub(super) fn is_dragging_edge(&self, edge: Edge) -> bool {
        self.edge_drag.is_some_and(|drag| drag.edge == edge)
    }

    /// The width the sidebar shows.
    pub(super) fn sidebar_width(&self, window: &Window, cx: &App) -> f32 {
        sidebar_width::shown(
            self.wanted_width(Edge::Sidebar, cx),
            sidebar_room(window, cx),
        )
    }

    /// The width the preview beside the grid shows in `room`.
    pub(super) fn panel_width(&self, room: PanelRoom, cx: &App) -> f32 {
        room.width(self.wanted_width(Edge::Panel, cx))
    }

    /// An element over `edge` at `x` pixels from the window's left edge that grabs it, with the
    /// resize cursor over it. It is a child of the row of the sidebar and the grid after the
    /// grid's column, so it lies over the outermost pixels of what lies on each side of it.
    pub(super) fn render_edge(&self, edge: Edge, x: f32, cx: &Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let dragging = self.is_dragging_edge(edge);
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
                        let pointer = f32::from(event.position.x);
                        if event.click_count == 2 {
                            set_saved_width(edge, None, cx);
                        } else {
                            this.update(cx, |this, cx| this.press_edge(edge, pointer - x, cx));
                        }
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() || !this.read(cx).is_dragging_edge(edge) {
                            return;
                        }
                        let pointer = f32::from(event.position.x);
                        // A move with no button down means the release went elsewhere.
                        this.update(cx, |this, cx| match event.pressed_button {
                            Some(_) => this.drag_edge(pointer, window, cx),
                            None => this.end_edge_drag(cx),
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && this.read(cx).is_dragging_edge(edge) {
                        this.update(cx, Self::end_edge_drag);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(x - EDGE_REACH))
        .w(px(2. * EDGE_REACH))
    }

    /// The left edge of the preview beside the grid that is `width` wide, in pixels from the
    /// window's left edge.
    pub(super) fn panel_edge_x(width: f32, window: &Window) -> f32 {
        f32::from(window.viewport_size().width) - BOX_SPACING - width - GAP
    }

    /// Starts a drag of `edge` from a press `offset` pixels right of it. The shells keep their
    /// sizes until the drag ends.
    fn press_edge(&mut self, edge: Edge, offset: f32, cx: &mut Context<Self>) {
        self.edge_drag = Some(EdgeDrag {
            edge,
            offset,
            width: saved_width(edge, cx),
        });
        self.hold_terminal_sizes(true, cx);
        cx.notify();
    }

    /// Follows the pointer at `pointer` pixels from the window's left edge.
    fn drag_edge(&mut self, pointer: f32, window: &Window, cx: &mut Context<Self>) {
        let Some(drag) = self.edge_drag else {
            return;
        };
        let x = pointer - drag.offset;
        let width = match drag.edge {
            Edge::Sidebar => sidebar_width::dragged(x, sidebar_room(window, cx)),
            // A panel without width would have its edge at `panel_edge_x(0.)`, so the panel is
            // as wide as that lies right of `x`.
            Edge::Panel => self
                .panel_room(window, cx)
                .dragged(Self::panel_edge_x(0., window) - x),
        };
        if drag.width == Some(width) {
            return;
        }
        self.edge_drag = Some(EdgeDrag {
            width: Some(width),
            ..drag
        });
        cx.notify();
    }

    /// Ends a drag of an edge: every window gets the new width, and the shells their sizes.
    fn end_edge_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.edge_drag.take() else {
            return;
        };
        self.hold_terminal_sizes(false, cx);
        set_saved_width(drag.edge, drag.width, cx);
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

/// The width of `edge` that every window reads, in characters, or `None` for the default.
fn saved_width(edge: Edge, cx: &App) -> Option<u16> {
    match edge {
        Edge::Sidebar => settings::sidebar_width(cx),
        Edge::Panel => settings::panel_width(cx),
    }
}

fn set_saved_width(edge: Edge, width: Option<u16>, cx: &mut App) {
    match edge {
        Edge::Sidebar => settings::set_sidebar_width(width, cx),
        Edge::Panel => settings::set_panel_width(width, cx),
    }
}

/// What the sidebar's width depends on in this window.
fn sidebar_room(window: &Window, cx: &App) -> Room {
    Room {
        character: f32::from(look::character_width(window, cx)),
        default: look::scaled(SIDEBAR_WIDTH, cx),
        buttons: look::toolbar_buttons_width(toolbar::has_window_buttons_at_left(window), cx),
        window: f32::from(window.viewport_size().width),
    }
}

#[cfg(test)]
pub(super) mod tests;
