//! The preview in a window: its open, its close, its place, and its sheet over the window or its
//! panel beside it, from `docs/design.md`, sections "Sidebar" and "Look". This module is in the
//! shell.

use gpui::{
    App, Context, Div, Entity, Focusable, Hsla, MouseButton, Window, container_query, div,
    prelude::*, px,
};

use super::sidebar::hand_off;
use super::{GridFrame, RutaWindow, TERMINALS_INSET};
use crate::look::{
    self, BOX_SPACING, GAP, PADDING, PANEL_WIDTH, SHEET_MARGIN, SHEET_WIDTH, TERMINAL_CORNER,
    VEIL_OPACITY,
};
use crate::menu::Handoff;
use crate::over_grid::{Opener, Transition};
use crate::position::Position;
use crate::preview::{PanelRoom, Place, SheetRoom};
use crate::preview_view::{PreviewEvent, PreviewView};
use crate::settings;

impl RutaWindow {
    /// How the diff in the preview shows, or `None` while the preview shows no diff.
    #[cfg(test)]
    pub(crate) fn diff_form(&self, cx: &App) -> Option<crate::preview::DiffForm> {
        self.preview()?.read(cx).diff_form(cx)
    }

    /// The preview, while it is open.
    pub(super) fn preview(&self) -> Option<&Entity<PreviewView>> {
        self.over_grid.preview().map(|open| &open.view)
    }

    /// Whether the preview or its read-only editor has the keyboard.
    pub(super) fn preview_has_keyboard(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.preview()
            .is_some_and(|view| view.read(cx).focus_handle(cx).contains_focused(window, cx))
    }

    /// Opens the preview of `target` over the window, at the line of `at` when a link names one.
    /// `opener` says where the keyboard goes when it closes.
    pub(super) fn open_preview(
        &mut self,
        target: crate::sidebar::Target,
        at: Option<Position>,
        opener: Opener,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.root(cx) else {
            return;
        };
        let view = cx.new(|cx| PreviewView::new(target, at, &root, window, cx));
        let subscribed = Self::open_subscribed_view(
            view,
            window,
            cx,
            |this, event: &PreviewEvent, window, cx| match event {
                PreviewEvent::Close => this.close_preview(window, cx),
                PreviewEvent::Run(command) => this.run_from_preview(*command, window, cx),
                // The system's default app of a folder is the file manager, which opens the
                // folder itself. "Show in file manager" would select it in its parent.
                PreviewEvent::OpenFolder(path) => {
                    hand_off(Handoff::OpenWithDefaultApp, path, cx);
                }
            },
        );
        self.change_over_grid(Transition::OpenPreview(subscribed, opener), window, cx);
    }

    /// Closes the preview and gives the keyboard back to where the preview opened from.
    pub(super) fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::ClosePreview, window, cx);
    }

    /// Where the open preview shows: beside the grid when it was moved there and the window
    /// has room for it, and over the window otherwise.
    pub(super) fn preview_place(&self, window: &Window, cx: &App) -> Option<Place> {
        self.preview()?;
        let frame = self.grid_frame(self.sidebar_width(window, cx), window, cx);
        Some(frame.preview_place())
    }

    /// Moves the preview to `place`, and every preview that opens after it. A preview that
    /// comes over the window takes the keyboard, as it does when it opens there.
    pub(super) fn place_preview(
        &mut self,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        settings::set_preview_place(place, cx);
        let Some(view) = self.preview().cloned() else {
            return;
        };
        view.update(cx, |view, cx| view.set_place(place, cx));
        if self.preview_place(window, cx) == Some(Place::Over)
            && !self.preview_has_keyboard(window, cx)
        {
            view.read(cx).keyboard_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// The preview beside the grid, a panel at the window's right in the column of the grid
    /// that `frame` lays out, while `frame` has room for it.
    pub(super) fn render_panel(&self, frame: &GridFrame, cx: &Context<Self>) -> Option<Div> {
        let view = self.preview()?.clone();
        let width = frame.panel_width?;
        Some(Self::panel(view, width, cx))
    }

    /// The preview over the window, a sheet on the window's middle, while `frame` has no room
    /// for the panel. The sheet lies over the veil of `render_veil`, over the Shelf and over
    /// the sidebar where it reaches it. It is at most as wide as the terminals of `frame` less
    /// the sheet's margin at each side, as it was in the middle of the grid.
    pub(super) fn render_sheet(&self, frame: &GridFrame, window: &Window) -> Option<Div> {
        let view = self.preview()?.clone();
        let terminals = f32::from(frame.grid_size(window.viewport_size()).width) - 2. * GAP;
        frame
            .panel_width
            .is_none()
            .then(|| Self::sheet(view, terminals - 2. * SHEET_MARGIN))
    }

    /// The veil under the preview's sheet while the preview is over the window, which lets the
    /// terminals show through and takes their clicks (`docs/design.md`, Look). A click on it
    /// closes the preview, as Esc does. It covers the grid's column. The Shelf lies over it
    /// with a veil of its own, so a click on a shelf entry restores its terminal.
    pub(super) fn render_veil(&self, frame: &GridFrame, cx: &Context<Self>) -> Option<Div> {
        self.preview_veil(frame, cx)
            .map(|veil| veil.debug_selector(|| "preview-veil".into()))
    }

    /// The veil over the sidebar while the preview is over the window, which takes the
    /// sidebar's clicks as `render_veil` takes the terminals'.
    pub(super) fn render_sidebar_veil(&self, frame: &GridFrame, cx: &Context<Self>) -> Option<Div> {
        self.preview_veil(frame, cx)
            .map(|veil| veil.debug_selector(|| "sidebar-veil".into()))
    }

    /// A veil that a click closes the preview on, while the preview is over the window.
    fn preview_veil(&self, frame: &GridFrame, cx: &Context<Self>) -> Option<Div> {
        self.preview()?;
        frame.panel_width.is_none().then(|| {
            Self::closing_layer(&[MouseButton::Left], Self::close_preview, cx).bg(veil(cx))
        })
    }

    /// The panel beside the grid, `width` wide, with a terminal's corner and the focused
    /// terminal's background. Its top is level with the terminals' top, and it keeps a box's
    /// space from the window's right and bottom edges (`docs/design.md`, Look). It lies in the
    /// right padding of the grid's column, whose top is a gap above the terminals' top.
    fn panel(view: Entity<PreviewView>, width: f32, cx: &Context<Self>) -> Div {
        div()
            .debug_selector(|| "preview-panel".into())
            .absolute()
            .top(px(GAP))
            .right(px(BOX_SPACING))
            .bottom(px(BOX_SPACING))
            .w(px(width))
            .bg(look::hsla(look::theme(cx).terminal(true)))
            .rounded(px(TERMINAL_CORNER))
            .overflow_hidden()
            .child(view)
    }

    /// The preview's sheet on the window's middle, in the row of the sidebar and the grid's
    /// column, whose top is the grid's top, a gap above the toolbar's bottom. The sheet keeps
    /// the sheet's margin from the window's sides and bottom edge, also while the Shelf shows.
    /// The sheet's width depends on the room inside the margins, so the sheet is laid out once
    /// GPUI knows that room. A press beside the sheet reaches the veil, the Shelf or the
    /// sidebar under it.
    fn sheet(view: Entity<PreviewView>, widest: f32) -> Div {
        let buttons = [MouseButton::Left];
        let room = container_query(move |room, window, cx| {
            // An update and not a read, because the decode of an image needs the app mutably.
            let fit = view.update(cx, |view, cx| view.sheet_fit(window, cx));
            let width = SheetRoom {
                usual: look::scaled(SHEET_WIDTH, cx),
                widest: f32::from(room.width).min(widest),
                body_height: f32::from(room.height) - look::bar_height(cx) - look::bar_height(cx),
                body_padding: PADDING,
            }
            .sheet_width(fit);
            let sheet = look::sheet(cx)
                .debug_selector(|| "preview-sheet".into())
                .occlude()
                .h_full()
                .w(px(width))
                .child(view);
            div()
                .size_full()
                .flex()
                .justify_center()
                .child(super::keeps_presses(sheet, &buttons))
        });
        div()
            .absolute()
            .inset_0()
            .pt(px(GAP + SHEET_MARGIN))
            .pb(px(SHEET_MARGIN))
            .px(px(TERMINALS_INSET + SHEET_MARGIN))
            .child(room)
    }
}

/// The color of the veil over the terminals and the Shelf while the preview is over the window:
/// the window's background, which they show through.
pub(super) fn veil(cx: &App) -> Hsla {
    look::hsla(look::theme(cx).window_background).opacity(VEIL_OPACITY)
}

/// The room for the preview beside the grid in `window`, whose grid lies in `frame` without it.
/// The window lays out the grid and the panel by it.
pub(super) fn panel_room(frame: &GridFrame, window: &Window, cx: &App) -> PanelRoom {
    PanelRoom {
        // The terminals' boxes lie a gap inside the grid's edges, and the panel's width is
        // compared with the grid as it shows.
        grid_width: f32::from(frame.grid_size(window.viewport_size()).width) - 2. * GAP,
        spacing: BOX_SPACING,
        character: f32::from(look::character_width(window, cx)),
        default: look::scaled(PANEL_WIDTH, cx),
    }
}
