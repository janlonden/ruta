//! Mouse drags on the grid in a window, from `docs/design.md`, section "Mouse". This module is
//! in the shell: `pointer::Drag` decides what a move and a release do, and this file hands it
//! GPUI's events. Clicks and drags inside a terminal's text belong to `TerminalView`.

use std::path::PathBuf;

use gpui::{
    App, Bounds, Context, CursorStyle, Div, ExternalPaths, HitboxBehavior, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, canvas, div,
    point, prelude::*, px, size,
};

use super::RutaWindow;
use crate::command::Platform;
use crate::grid::{Direction, TerminalId};
use crate::look::{self, DROP_TARGET_OPACITY, EDGE_REACH};
use crate::menu::Menu;
use crate::pointer::{self, Area, Drag, Moved, Position};
use crate::settings;
use crate::shell_quoting;
use crate::sidebar_view::DraggedEntry;

/// The tint over a terminal that a drag would drop on: a title that would swap, or files and
/// a sidebar entry whose paths it would type.
fn drop_target_tint(cx: &App) -> Hsla {
    look::hsla(look::theme(cx).accent).opacity(DROP_TARGET_OPACITY)
}

impl RutaWindow {
    /// Whether an edge or a title is being dragged.
    #[cfg(all(test, unix))]
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Wraps a terminal's title row so that a press on it can start a title drag.
    pub(super) fn title_handle(
        id: TerminalId,
        title_row: impl IntoElement,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex_none()
            .debug_selector(move || format!("title-{}", id.0))
            .child(title_row)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.press_title(id, event.position, window, cx);
                    // The window would take the keyboard back from the terminal.
                    window.prevent_default();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let menu = Menu::for_terminal(settings::config(cx), Platform::current());
                    this.open_terminal_menu(id, menu, event.position, window, cx);
                    // The window would take the keyboard back from the menu.
                    window.prevent_default();
                }),
            )
    }

    /// Tints the terminal that a dragged title would swap with.
    pub(super) fn mark_drop_target(
        &self,
        id: TerminalId,
        terminal: Div,
        cx: &Context<Self>,
    ) -> Div {
        if self.drag.and_then(|drag| drag.swap_target()) != Some(id) {
            return terminal;
        }
        terminal.child(div().absolute().inset_0().bg(drop_target_tint(cx)))
    }

    /// Lets files from another app, or an entry dragged from the sidebar, drop on terminal
    /// `id`, which types their paths. While such a drag is over the terminal it has the tint
    /// of a terminal that a dragged title would swap with.
    pub(super) fn take_drops(id: TerminalId, terminal: Div, cx: &Context<Self>) -> Div {
        let tint = drop_target_tint(cx);
        terminal
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                this.drop_paths(id, paths.paths(), window, cx);
            }))
            .on_drop(cx.listener(move |this, entry: &DraggedEntry, window, cx| {
                if let Some(path) = this.sidebar(cx).dragged_path(&entry.lines, entry.index) {
                    this.drop_paths(id, &[path], window, cx);
                }
            }))
            // The layer exists only during a drag, so it never stands between the text and
            // the pointer otherwise.
            .when(cx.has_active_drag(), |terminal| {
                terminal.child(
                    div()
                        .absolute()
                        .inset_0()
                        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(tint))
                        .drag_over::<DraggedEntry>(move |style, _, _, _| style.bg(tint)),
                )
            })
    }

    /// Gives terminal `id` the keyboard and types `paths` into it as pasted text, quoted for
    /// its shell.
    fn drop_paths(
        &mut self,
        id: TerminalId,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.terminal(id).cloned() else {
            return;
        };
        let Some(text) = shell_quoting::dropped_paths(paths, view.read(cx).shell_kind()) else {
            return;
        };
        self.focus_on(id, window, cx);
        view.update(cx, |view, cx| view.paste_text(&text, cx));
    }

    /// An element over the whole grid that grabs edges and follows drags. It is the first child
    /// of the grid. Its edge bands cover the gaps between terminals and stop short of the text,
    /// so the terminals in front of it cover only the outermost 2 pixels of a band, and a press
    /// on a terminal's padding there still reaches the band.
    /// Painted last, it would also leave its key context at the end of GPUI's frame, and
    /// `Window::bindings_for_action` reads the key bindings from that context.
    pub(super) fn render_drag_layer(&self, cx: &Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let drag_cursor = match &self.drag {
            Some(Drag::Edge(edge)) => Some(resize_cursor(edge.side)),
            Some(Drag::Title { moving: true, .. }) => Some(CursorStyle::ClosedHand),
            Some(Drag::Title { moving: false, .. }) | None => None,
        };
        canvas(
            {
                // A drag renders the window on every cell the pointer crosses, so the bands
                // read the grid from the window instead of a copy of it.
                let this = this.clone();
                move |bounds, window, cx| {
                    let grid = this.read(cx).arrangement.grid();
                    pointer::edge_zones(grid, area(bounds), EDGE_REACH)
                        .into_iter()
                        .map(|(edge, zone)| {
                            let zone = Bounds::new(
                                bounds.origin + point(px(zone.x), px(zone.y)),
                                size(px(zone.width), px(zone.height)),
                            );
                            (edge, window.insert_hitbox(zone, HitboxBehavior::BlockMouse))
                        })
                        .collect::<Vec<_>>()
                }
            },
            move |bounds, zones, window, _| {
                for (edge, hitbox) in &zones {
                    window.set_cursor_style(resize_cursor(edge.side), hitbox);
                }
                if let Some(cursor) = drag_cursor {
                    window.set_window_cursor_style(cursor);
                }
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if !phase.bubble() || event.button != MouseButton::Left {
                            return;
                        }
                        // A band hidden behind a box over the window or the preview is not hovered.
                        if !zones.iter().any(|(_, hitbox)| hitbox.is_hovered(window)) {
                            return;
                        }
                        let position = event.position - bounds.origin;
                        let edge = pointer::edge_at(
                            this.read(cx).arrangement.grid(),
                            area(bounds),
                            f32::from(position.x),
                            f32::from(position.y),
                            EDGE_REACH,
                        );
                        let Some(edge) = edge else {
                            return;
                        };
                        this.update(cx, |this, cx| {
                            this.drag = Some(Drag::Edge(edge));
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() || this.read(cx).drag.is_none() {
                            return;
                        }
                        // A move with no button down means the release went elsewhere.
                        this.update(cx, |this, cx| match event.pressed_button {
                            Some(_) => this.drag_to(event.position, bounds, window, cx),
                            None => this.end_drag(window, cx),
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() && this.read(cx).drag.is_some() {
                        this.update(cx, |this, cx| this.end_drag(window, cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn press_title(
        &mut self,
        id: TerminalId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_on(id, window, cx);
        if self.arrangement.can_drag() {
            self.drag = Some(Drag::title(id, self::position(position)));
        }
    }

    /// Follows the pointer at `position` in window coordinates over the grid at `bounds`.
    fn drag_to(
        &mut self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag else {
            return;
        };
        let origin = self::position(bounds.origin);
        match drag.moved(
            &self.arrangement,
            area(bounds),
            origin,
            self::position(position),
        ) {
            Moved::Nothing => return,
            Moved::Drag(drag) => self.drag = Some(drag),
            Moved::Arrangement(arrangement) => self.set_arrangement(arrangement, window, cx),
        }
        cx.notify();
    }

    fn end_drag(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            self.change_arrangement(|arrangement| drag.dropped(arrangement), window, cx);
            // The steps of an edge drag changed the arrangement without saving it.
            crate::windows::save_soon(cx);
        }
        cx.notify();
    }
}

fn position(point: Point<Pixels>) -> Position {
    Position {
        x: f32::from(point.x),
        y: f32::from(point.y),
    }
}

fn area(bounds: Bounds<Pixels>) -> Area {
    Area {
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    }
}

fn resize_cursor(side: Direction) -> CursorStyle {
    match side {
        Direction::Left | Direction::Right => CursorStyle::ResizeLeftRight,
        Direction::Up | Direction::Down => CursorStyle::ResizeUpDown,
    }
}
