//! The titles and marks of a window's terminals, the field that renames a terminal and the
//! window's own title, from `docs/design.md`, section "Titles and marks". This module is in
//! the shell.

use alacritty_terminal::vte::ansi::Rgb;
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, Focusable, IntoElement, LineCap, LineJoin,
    PathBuilder, PathStyle, Pixels, StrokeOptions, Subscription, Window, canvas, div, point,
    prelude::*, px,
};

use super::{OpenBox, RutaWindow, focus_word};
use crate::colors::Theme;
use crate::grid::TerminalId;
use crate::look::{
    self, ENDED_MARK_CHECK, ENDED_MARK_CROSS, ENDED_MARK_SIZE, ENDED_MARK_THICKNESS,
    MARK_RING_THICKNESS, MARK_SIZE, PADDING, PART_GAP, TITLE_WEIGHT,
};
use crate::over_grid::Transition;
use crate::rename_field::{RenameEvent, RenameField};
use crate::status::{Ending, Mark, Status};

/// The field that edits a terminal's title, while it is open.
pub(super) struct Renaming {
    id: TerminalId,
    field: Entity<RenameField>,
    _done: Subscription,
}

impl Renaming {
    /// The focus handle that gives the field the keyboard.
    pub(super) fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.field.read(cx).focus_handle(cx)
    }
}

impl RutaWindow {
    /// The title and mark of terminal `id`.
    pub(crate) fn status(&self, id: TerminalId) -> Option<&Status> {
        self.arrangement.status(id)
    }

    /// Kit's field in the open rename field, or `None` while it is closed.
    #[cfg(all(test, unix))]
    pub(super) fn rename_input(
        &self,
        cx: &App,
    ) -> Option<Entity<gpui_kit::component::input::InputState>> {
        self.renaming()
            .map(|renaming| renaming.field.read(cx).input().clone())
    }

    /// Opens the field that edits the focused terminal's title, filled with its current
    /// rename.
    pub(super) fn rename_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.arrangement.focused() else {
            return;
        };
        let Some(status) = self.status(id) else {
            return;
        };
        let name = status.name().unwrap_or_default().to_string();
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let field = cx.new(|cx| RenameField::new(&name, window, cx));
            let done = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
                if let RenameEvent::Confirm(name) = event {
                    this.change_arrangement(|arrangement| arrangement.rename(id, name), window, cx);
                }
                this.close_box(window, cx);
            });
            OpenBox::Rename(Renaming {
                id,
                field,
                _done: done,
            })
        });
    }

    /// The field that edits a terminal's title, while it is open.
    fn renaming(&self) -> Option<&Renaming> {
        let OpenBox::Rename(renaming) = self.over_grid.open_box()? else {
            return None;
        };
        Some(renaming)
    }

    /// Gives the window the focused terminal's title, so that the Window menu, Mission Control
    /// and the task bar name the window by it. The window asks the system only when the title
    /// changed, because every render calls this.
    pub(super) fn follow_window_title(&mut self, window: &mut Window) {
        let title = self.arrangement.window_title().unwrap_or(crate::APP_NAME);
        if self.window_title == title {
            return;
        }
        window.set_window_title(title);
        self.window_title = title.to_string();
    }

    /// The row above a terminal's text: its mark, and its title or the field that edits it.
    /// The title of a terminal without the focus is dim.
    pub(super) fn render_title_row(
        &self,
        id: TerminalId,
        focused: bool,
        cx: &App,
    ) -> impl IntoElement {
        let theme = look::theme(cx);
        let color = theme.text(!focused);
        let status = self.status(id);
        let mark = status.map_or(Mark::Idle, Status::mark);
        let title: AnyElement = match self.renaming() {
            Some(renaming) if renaming.id == id => renaming.field.clone().into_any_element(),
            _ => div()
                .debug_selector(move || format!("title-text-{}: {}", id.0, focus_word(focused)))
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(TITLE_WEIGHT)
                .text_color(look::hsla(color))
                .child(status.map_or_else(String::new, |status| status.title().to_string()))
                .into_any_element(),
        };
        div()
            .debug_selector(move || format!("title-row-{}: {mark:?}", id.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PART_GAP))
            .h(px(look::title_row_height(cx)))
            .px(px(PADDING))
            .child(
                div()
                    .flex_none()
                    .debug_selector(move || format!("title-mark-{}", id.0))
                    .child(render_mark(mark, theme)),
            )
            .child(title)
    }
}

/// A terminal's mark. Idle, running and attention are dots: hollow when idle, filled with the
/// accent when running and yellow for attention. The ended mark is a red cross for a failed
/// command and a green check for a finished one, drawn as lines so it reads without color.
pub(crate) fn render_mark(mark: Mark, theme: &Theme) -> AnyElement {
    let fill = match mark {
        Mark::Idle => None,
        Mark::Running => Some(theme.accent),
        Mark::Attention => Some(theme.yellow()),
        Mark::Ended(Ending::Failed) => {
            return render_lines(&ENDED_MARK_CROSS, theme.red()).into_any_element();
        }
        Mark::Ended(Ending::Finished) => {
            return render_lines(&ENDED_MARK_CHECK, theme.green()).into_any_element();
        }
    };
    let dot = div()
        .flex_none()
        .size(px(MARK_SIZE))
        .rounded_full()
        .border(px(MARK_RING_THICKNESS));
    match fill {
        Some(color) => dot.bg(look::hsla(color)).border_color(look::hsla(color)),
        None => dot.border_color(look::hsla(theme.dim)),
    }
    .into_any_element()
}

/// The polylines of `lines` in `color`, in the box of `ENDED_MARK_SIZE` that stands out of the
/// place of a dot on each side. The app's font may lack a cross and a check, so they are
/// lines, as the check of a done task is.
fn render_lines(lines: &'static [&'static [(f32, f32)]], color: Rgb) -> Div {
    let color = look::hsla(color);
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let side = bounds.size.width;
        let options = StrokeOptions {
            line_width: ENDED_MARK_THICKNESS,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        };
        let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(options));
        for line in lines {
            let mut points = line
                .iter()
                .map(|&(x, y)| bounds.origin + point(side * x, side * y));
            if let Some(start) = points.next() {
                path.move_to(start);
                points.for_each(|to| path.line_to(to));
            }
        }
        // A path that fails to build leaves the place of the mark empty, and the title still
        // names the command that ended.
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    div()
        .flex_none()
        .size(px(ENDED_MARK_SIZE))
        .mx(px((MARK_SIZE - ENDED_MARK_SIZE) / 2.))
        .child(canvas(|_, _, _| {}, paint).size_full())
}
