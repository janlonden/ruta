//! Minimizing and restoring terminals, their titles and marks, and the minimized bar, from
//! `docs/design.md`, sections "Titles and marks" and "Minimized terminals". This module is in
//! the shell.

use std::time::{Duration, Instant};

use alacritty_terminal::vte::ansi::Rgb;
use gpui::{
    AnyElement, App, AsyncWindowContext, Bounds, Context, Div, Entity, FontWeight, IntoElement,
    LineCap, LineJoin, MouseButton, MouseDownEvent, PathBuilder, PathStyle, Pixels, SharedString,
    StrokeOptions, Subscription, Task, WeakEntity, Window, canvas, div, point, prelude::*, px,
};

use super::{OpenBox, RutaWindow, claude_session};
use crate::actions::{RestoreMinimized, shown_key};
use crate::arrangement::Arrangement;
use crate::colors::Theme;
use crate::grid::TerminalId;
use crate::look::{
    self, BAR_ITEM_GAP, ENDED_MARK_CHECK, ENDED_MARK_CROSS, ENDED_MARK_SIZE, ENDED_MARK_THICKNESS,
    MARK_SIZE, MINIMIZED_BAR_PADDING, MINIMIZED_TITLE_MAX_WIDTH, PADDING, PART_GAP,
    TITLE_ROW_HEIGHT,
};
use crate::pty::Foreground;
use crate::rename_field::{RenameEvent, RenameField};
use crate::settings;
use crate::status::{Ending, Found, Mark, MinimizedTerminal, Round, Status};
use crate::toolbar;

/// How often the window asks for the command in the foreground of each terminal. Nothing
/// signals a change of the foreground process group, so the window polls it.
pub(crate) const STATUS_INTERVAL: Duration = Duration::from_millis(500);

/// The field that edits a terminal's title, while it is open.
pub(super) struct Renaming {
    id: TerminalId,
    field: Entity<RenameField>,
    _done: Subscription,
}

impl RutaWindow {
    /// The title and mark of terminal `id`.
    pub(crate) fn status(&self, id: TerminalId) -> Option<&Status> {
        self.arrangement.status(id)
    }

    /// Takes a terminal out of the grid. Its shell keeps running.
    pub(super) fn minimize(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        let command = self
            .terminal(id)
            .and_then(|view| view.read(cx).pty().foreground_command());
        let minimize = |arrangement: &Arrangement| arrangement.minimize(id, command.as_deref());
        if self.change_arrangement(minimize, window, cx) {
            self.focus_terminal(window, cx);
        }
    }

    /// Puts a minimized terminal back on the grid and gives it the keyboard. Every way of
    /// restoring comes here, and an open preview closes, because the sheet covers the grid
    /// and would stay drawn without the keyboard.
    pub(super) fn restore(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(restored) = self.arrangement.restore(id) else {
            return;
        };
        // The preview closes before the arrangement changes, as the restore key closes it
        // before its command runs (`keyboard::closes_preview`).
        self.close_preview(window, cx);
        self.set_arrangement(restored, window, cx);
        self.focus_terminal(window, cx);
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

    /// Minimizes the focused terminal.
    pub(super) fn minimize_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.arrangement.focused() {
            self.minimize(id, window, cx);
        }
    }

    /// Restores the terminal at a position in the minimized bar, counted from 0.
    pub(super) fn restore_at(
        &mut self,
        position: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(&id) = self.arrangement.minimized().get(position) {
            self.restore(id, window, cx);
        }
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
        let returns_to = self.keyboard(window, cx);
        let field = cx.new(|cx| RenameField::new(&name, window, cx));
        let done = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
            if let RenameEvent::Confirm(name) = event {
                this.change_arrangement(|arrangement| arrangement.rename(id, name), window, cx);
            }
            this.close_box(window, cx);
        });
        let renaming = Renaming {
            id,
            field,
            _done: done,
        };
        self.open_box(OpenBox::Rename(renaming), returns_to, cx);
    }

    /// The field that edits a terminal's title, while it is open.
    fn renaming(&self) -> Option<&Renaming> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::Rename(renaming) => Some(renaming),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Settings(_)
            | OpenBox::ThemePicker(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// Asks each terminal for its command in the foreground and the last command its shell
    /// reported once per `STATUS_INTERVAL` until the window closes, and updates the titles
    /// and marks that changed. A changed folder starts a save.
    pub(super) fn poll_statuses(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let step = async |this: &WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let foregrounds = foregrounds(this, cx).await?;
            let claude_codes = this.update_in(cx, |this, window, cx| {
                let found: Vec<(TerminalId, Found)> = foregrounds
                    .iter()
                    .map(|(id, foreground)| {
                        let command = foreground
                            .as_ref()
                            .map(|foreground| foreground.name.as_str());
                        let last_ended = this
                            .terminal(*id)
                            .and_then(|view| view.read(cx).pty().command_report().last_ended());
                        (
                            *id,
                            Found {
                                command,
                                last_ended,
                            },
                        )
                    })
                    .collect();
                // The shell's marks carry the instants of `Instant::now`, so the round's
                // instant comes from the same clock.
                let round = Round {
                    now: Instant::now(),
                    notify_after: settings::config(cx).notify_after,
                };
                let window_active = window.is_window_active();
                let claude_code = this
                    .arrangement
                    .new_commands(&found)
                    .any(|(id, command)| this.runs_claude_code(id, command, cx));
                this.change_arrangement(
                    |arrangement| arrangement.poll(&found, window_active, round),
                    window,
                    cx,
                );
                this.save_after_folder_change(cx);
                if claude_code {
                    crate::claude_notifications::claude_code_started(cx);
                }
                this.claude_codes(&foregrounds, cx)
            })?;
            claude_session::record_claude_sessions(this, claude_codes, cx).await
        };
        Self::every(STATUS_INTERVAL, step, window, cx)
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
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(look::hsla(color))
                .child(status.map_or_else(String::new, |status| status.title().to_string()))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PART_GAP))
            .h(px(look::scaled(TITLE_ROW_HEIGHT, cx)))
            .px(px(PADDING))
            .child(render_mark(mark, theme))
            .child(title)
    }

    /// The minimized bar at the right end of the toolbar, with the first `shown` of the
    /// `minimized` terminals and a "+N" entry that counts the rest. It is empty while no
    /// terminal is minimized. A click on an entry restores its terminal, and a click on "+N"
    /// opens the command palette, which lists every minimized terminal first.
    pub(super) fn render_minimized_bar(
        mut minimized: Vec<MinimizedTerminal>,
        shown: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let title_max = px(look::scaled(MINIMIZED_TITLE_MAX_WIDTH, cx));
        let hidden = minimized.split_off(shown.min(minimized.len()));
        let entries: Vec<_> = minimized
            .into_iter()
            .enumerate()
            .map(|(position, terminal)| {
                let key = shown_key(&RestoreMinimized(position), None, window);
                let id = terminal.id;
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(PART_GAP))
                    .debug_selector(move || format!("minimized-{position}"))
                    .child(render_mark(terminal.mark, &theme))
                    .child(
                        div()
                            .max_w(title_max)
                            .truncate()
                            .child(SharedString::from(terminal.title)),
                    )
                    .children(key.map(|key| look::key_label(&key, &theme, cx)))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            // The toolbar under the entry would start to move the window.
                            cx.stop_propagation();
                            this.restore(id, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_minimized_menu(id, event.position, window, cx);
                            // The window would take the keyboard back from the menu.
                            window.prevent_default();
                        }),
                    )
            })
            .collect();
        let more = toolbar::more(&hidden).map(|more| {
            let entry = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(PART_GAP))
                .debug_selector(|| "minimized-more".into())
                .child(render_mark(more.mark, &theme))
                .child(toolbar::more_label(more.count))
                .cursor_pointer();
            Self::opens_palette(entry, cx)
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(BAR_ITEM_GAP))
            .px(px(MINIMIZED_BAR_PADDING))
            .children(entries)
            .children(more)
    }
}

/// The command in the foreground of each terminal with its process, or `None` for an idle
/// shell.
type Foregrounds = Vec<(TerminalId, Option<Foreground>)>;

/// The command in the foreground of each of the window's terminals, or an error once the
/// window has closed. On Unix each PTY answers with a few system calls on the main thread.
#[cfg(unix)]
fn foregrounds(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> impl Future<Output = anyhow::Result<Foregrounds>> {
    let foregrounds = this.update(cx, |this, cx| {
        this.terminals
            .iter()
            .map(|(&id, terminal)| (id, terminal.view.read(cx).pty().foreground()))
            .collect()
    });
    std::future::ready(foregrounds)
}

/// The command in the foreground of each of the window's terminals, or an error once the
/// window has closed. On Windows the answer lists every process on the system, so the
/// background executor takes one list for all the terminals (`docs/rust-standards.md`,
/// Ownership and speed).
#[cfg(windows)]
async fn foregrounds(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Foregrounds> {
    let (ids, pids): (Vec<TerminalId>, Vec<u32>) = this.update(cx, |this, cx| {
        this.terminals
            .iter()
            .map(|(&id, terminal)| (id, terminal.view.read(cx).pty().pid()))
            .unzip()
    })?;
    let foregrounds = cx
        .background_executor()
        .spawn(async move { crate::pty::newest_foregrounds(&pids) })
        .await;
    Ok(ids.into_iter().zip(foregrounds).collect())
}

/// A terminal's mark. Idle, running and attention are dots: hollow when idle, filled with the
/// accent when running and yellow for attention. The ended mark is a red cross for a failed
/// command and a green check for a finished one, drawn as lines so it reads without color.
fn render_mark(mark: Mark, theme: &Theme) -> AnyElement {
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
        .border_1();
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
