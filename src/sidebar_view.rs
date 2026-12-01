//! The sidebar, on the left of the window under the toolbar, from `docs/design.md`, section
//! "Sidebar". This module is in the shell. The view follows the folder that the window hands
//! it, lists the folder's root when the root or the files change, and emits what Enter opens,
//! which the window shows in the preview.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, Hsla, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, Pixels, Point, Render, ScrollStrategy, SharedString, Task,
    UniformListScrollHandle, Window, div, point, prelude::*, px, uniform_list,
};

use crate::actions::{
    CloseFolder, LeaveSidebar, OpenEntry, OpenFolder, SIDEBAR_CONTEXT, SelectNextEntry,
    SelectPreviousEntry,
};
use crate::file_tree;
use crate::git;
use crate::look::{
    self, ENTRY_CORNER_RADIUS, ENTRY_PADDING, PART_GAP, ROW_HEIGHT, SIDEBAR_INDENT, SIDEBAR_INSET,
};
use crate::pointer::Position;
use crate::sidebar::{Effect, Line, Press, ShownEntry, Sidebar, SidebarState, Target, View};
use crate::typing::typed;
use crate::watch;

/// How long the view waits after a file changes before it lists again, because a change
/// such as a checkout or a build writes many files.
const SETTLE: Duration = Duration::from_millis(150);

/// A sidebar entry while it is dragged, which a drop on a terminal types as a path
/// (`docs/design.md`, Mouse). GPUI takes the value of every row on every frame, so it shares
/// the row's name and the lines of the view and copies neither. The lines tell the drop
/// whether the sidebar still shows the lines that the drag started from.
#[derive(Clone)]
pub(crate) struct DraggedEntry {
    /// The entry's index in `lines`.
    pub(crate) index: usize,
    /// The lines of the view that the entry was dragged from.
    pub(crate) lines: Rc<[Line]>,
    /// The name the row shows, which follows the pointer.
    name: Arc<str>,
}

impl Render for DraggedEntry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        look::root_text(look::box_over_grid(cx), cx)
            .px(px(ENTRY_PADDING))
            .child(SharedString::from(Arc::clone(&self.name)))
    }
}

/// What the sidebar asks of the window.
pub(crate) enum SidebarEvent {
    Open(Target),
    /// A click selected a file or a change. The window replaces an open preview with it.
    Clicked(Target),
    /// A right-click selected an entry, and its context menu opens at the pointer.
    Menu(Point<Pixels>),
    /// Esc: the keyboard goes back to the focused terminal.
    Leave,
}

/// The sidebar with the listing and the file watcher behind it.
pub(crate) struct SidebarView {
    sidebar: Sidebar,
    /// The folder the view follows, which may be below the root.
    folder: Option<PathBuf>,
    focus_handle: FocusHandle,
    scroll: UniformListScrollHandle,
    locating: Option<Task<()>>,
    /// Present while the changes and the tree are listed.
    listing: Option<Task<()>>,
    /// Whether something changed while a listing ran, so it must run again.
    relist_again: bool,
    watcher: Option<notify::RecommendedWatcher>,
    /// Present while the root is watched.
    watching: Option<Task<()>>,
}

impl EventEmitter<SidebarEvent> for SidebarView {}

impl SidebarView {
    /// An empty sidebar that follows no folder yet.
    pub(crate) fn new(cx: &mut Context<Self>) -> SidebarView {
        SidebarView {
            sidebar: Sidebar::default(),
            folder: None,
            focus_handle: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            locating: None,
            listing: None,
            relist_again: false,
            watcher: None,
            watching: None,
        }
    }

    /// The entries, the selection and the state.
    pub(crate) fn sidebar(&self) -> &Sidebar {
        &self.sidebar
    }

    /// How far the list has scrolled, in pixels.
    #[cfg(test)]
    pub(crate) fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.0.borrow().base_handle.offset().y)
    }

    /// The folder the view follows, which is the focused terminal's folder.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The absolute path of the selected entry.
    pub(crate) fn selected_path(&self) -> Option<PathBuf> {
        self.sidebar.selected_path()
    }

    /// Moves the view to `folder`, and to its repo or worktree root.
    pub(crate) fn follow(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if self.folder.as_ref() == Some(&folder) {
            return;
        }
        self.folder = Some(folder.clone());
        self.locating = Some(cx.spawn(async move |this, cx| {
            let location = cx
                .background_spawn(async move { git::locate(&folder) })
                .await;
            // The update fails only once the window is closed, and then nothing shows the
            // sidebar.
            this.update(cx, |this, cx| {
                let (sidebar, moved) = std::mem::take(&mut this.sidebar).follow(location);
                this.sidebar = sidebar;
                if moved {
                    // A listing of the old root would be dropped anyway.
                    this.listing = None;
                    this.relist_again = false;
                    this.watch(cx);
                    this.relist(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Shows or hides the sidebar with the view it has.
    pub(crate) fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.change(|sidebar| sidebar.set_shown(shown));
        cx.notify();
    }

    /// Shows or hides the sidebar and switches to the view in `state`.
    pub(crate) fn set_state(&mut self, state: SidebarState, cx: &mut Context<Self>) {
        self.change(|sidebar| sidebar.set_state(state));
        self.apply(Effect::None, cx);
    }

    /// Switches to another view. It does not show a hidden sidebar.
    pub(crate) fn switch_to(&mut self, view: View, cx: &mut Context<Self>) {
        self.change(|sidebar| sidebar.switch_to(view));
        self.apply(Effect::None, cx);
    }

    /// Gives the sidebar the keyboard, with the first entry selected when none is.
    pub(crate) fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_first_if_none);
        self.scroll_to_selection();
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Shows or hides git-ignored files and lists the tree again.
    pub(crate) fn toggle_ignored(&mut self, cx: &mut Context<Self>) {
        self.act(Sidebar::toggle_ignored, cx);
    }

    /// Closes every folder of the file tree.
    pub(crate) fn close_all_folders(&mut self, cx: &mut Context<Self>) {
        self.act(|sidebar| (sidebar.close_all_folders(), Effect::None), cx);
    }

    /// Lists the changes and the tree of the root again, off the main thread.
    fn relist(&mut self, cx: &mut Context<Self>) {
        if self.listing.is_some() {
            self.relist_again = true;
            return;
        }
        let Some(location) = self.sidebar.location().cloned() else {
            return;
        };
        let expanded = self.sidebar.expanded().clone();
        let show_ignored = self.sidebar.show_ignored();
        self.listing = Some(cx.spawn(async move |this, cx| {
            let listed = location.clone();
            let (status, files) = cx
                .background_spawn(async move {
                    let status = match listed.git_dir {
                        Some(_) => git::status(&listed.root),
                        None => git::RepoStatus::default(),
                    };
                    (status, file_tree::list(&listed, &expanded, show_ignored))
                })
                .await;
            // The update fails only once the window is closed, and then nothing shows the
            // listing.
            this.update(cx, |this, cx| {
                this.listing = None;
                this.change(|sidebar| sidebar.set_contents(&location, status, files));
                this.watch_open_folders();
                this.scroll_to_selection();
                cx.notify();
                if std::mem::take(&mut this.relist_again) {
                    this.relist(cx);
                }
            })
            .ok();
        }));
    }

    /// Watches the root for changes, as `watch::root` says.
    fn watch(&mut self, cx: &mut Context<Self>) {
        self.watcher = None;
        self.watching = None;
        let Some(location) = self.sidebar.location().cloned() else {
            return;
        };
        let (watcher, mut events) = watch::root(&location);
        match watcher {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => {
                eprintln!("ruta: {} is not watched: {error}", location.root.display());
                return;
            }
        }
        let git_dir = location.git_dir;
        self.watching = Some(cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if !watch::matters(&event, git_dir.as_deref()) {
                    continue;
                }
                cx.background_executor().timer(SETTLE).await;
                while events.try_recv().is_ok() {}
                if this.update(cx, SidebarView::relist).is_err() {
                    break;
                }
            }
        }));
    }

    /// Outside a repo, adds a watch on each open folder.
    fn watch_open_folders(&mut self) {
        if let (Some(watcher), Some(location)) = (&mut self.watcher, self.sidebar.location()) {
            watch::open_folders(watcher, location, self.sidebar.expanded());
        }
    }

    /// Replaces the sidebar with what `change` makes of it.
    fn change(&mut self, change: impl FnOnce(Sidebar) -> Sidebar) {
        self.sidebar = change(std::mem::take(&mut self.sidebar));
    }

    /// Replaces the sidebar with what `change` makes of it, and carries out the effect.
    fn act(&mut self, change: impl FnOnce(Sidebar) -> (Sidebar, Effect), cx: &mut Context<Self>) {
        let (sidebar, effect) = change(std::mem::take(&mut self.sidebar));
        self.sidebar = sidebar;
        self.apply(effect, cx);
    }

    fn apply(&mut self, effect: Effect, cx: &mut Context<Self>) {
        match effect {
            Effect::None => {}
            Effect::Relist => self.relist(cx),
            Effect::Open(target) => cx.emit(SidebarEvent::Open(target)),
            Effect::Clicked(target) => cx.emit(SidebarEvent::Clicked(target)),
            Effect::Menu(at) => cx.emit(SidebarEvent::Menu(point(px(at.x), px(at.y)))),
        }
        self.scroll_to_selection();
        cx.notify();
    }

    fn scroll_to_selection(&self) {
        if let Some(line) = self.sidebar.selected_line() {
            self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
        }
    }

    fn select_next(&mut self, _: &SelectNextEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_next);
        self.apply(Effect::None, cx);
    }

    fn select_previous(&mut self, _: &SelectPreviousEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_previous);
        self.apply(Effect::None, cx);
    }

    fn open_folder(&mut self, _: &OpenFolder, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::right, cx);
    }

    fn close_folder(&mut self, _: &CloseFolder, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::left, cx);
    }

    fn open_entry(&mut self, _: &OpenEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::confirm, cx);
    }

    /// A press on the entry at `index` of the list. It moves the keyboard here, and the
    /// sidebar decides what else the press does.
    fn pressed(&mut self, index: usize, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        self.act(|sidebar| sidebar.press(index, press), cx);
    }

    /// A typed letter jumps to an entry. The executor's clock, unlike `Instant::now`, moves
    /// only when a test moves it.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = typed(event) else {
            return;
        };
        let now = cx.background_executor().now();
        self.change(|sidebar| sidebar.type_text(text, now));
        self.apply(Effect::None, cx);
        cx.stop_propagation();
    }
}

impl Focusable for SidebarView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let focused = self.focus_handle.contains_focused(window, cx);
        let lines = Rc::clone(self.sidebar.lines());
        let selected = self.sidebar.selected();
        // The selected entry has a faint fill, and the focused terminal's background while the
        // sidebar has the keyboard (`docs/design.md`, Look).
        let selection = if focused {
            look::hsla(theme.terminal_background)
        } else {
            look::selection(&theme, theme.window_background)
        };
        let count = lines.len();
        let line_height = look::scaled(ROW_HEIGHT, cx);
        let view = cx.entity();
        let list = uniform_list("sidebar", count, move |range, _, _| {
            let theme = &theme;
            range
                .map(|line| {
                    // The line spans the sidebar, and the entry inside it ends short of both
                    // edges.
                    let line_div = div().h(px(line_height)).w_full().px(px(SIDEBAR_INSET));
                    let inner = div().size_full().flex().items_center();
                    match &lines[line] {
                        Line::Heading(heading) => line_div.child(
                            inner
                                .px(px(ENTRY_PADDING))
                                .text_color(look::hsla(theme.dim))
                                .child(*heading),
                        ),
                        Line::Entry { index, shown } => line_div.child(render_entry(
                            inner,
                            &Click {
                                view: view.clone(),
                                index: *index,
                            },
                            &lines,
                            shown,
                            theme,
                            (selected == Some(*index)).then_some(selection),
                        )),
                    }
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        div()
            .key_context(SIDEBAR_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::close_folder))
            .on_action(cx.listener(Self::open_entry))
            .on_action(cx.listener(|_, _: &LeaveSidebar, _, cx| cx.emit(SidebarEvent::Leave)))
            .on_key_down(cx.listener(Self::key_down))
            .size_full()
            .flex()
            .flex_col()
            .pb(px(SIDEBAR_INSET))
            .child(list)
    }
}

/// What a click on an entry needs: the view to tell, and the entry's index.
struct Click {
    view: gpui::Entity<SidebarView>,
    index: usize,
}

impl Click {
    /// A handler for both buttons that tells the view where the press landed.
    fn handler(&self, on_arrow: bool) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let (view, index) = (self.view.clone(), self.index);
        move |event, window, cx| {
            let press = match event.button {
                MouseButton::Left => Press::Left {
                    on_arrow,
                    clicks: event.click_count,
                },
                MouseButton::Right => Press::Right {
                    at: Position {
                        x: f32::from(event.position.x),
                        y: f32::from(event.position.y),
                    },
                },
                MouseButton::Middle | MouseButton::Navigate(_) => return,
            };
            view.update(cx, |this, cx| this.pressed(index, press, window, cx));
            // The sidebar would take the keyboard back from a menu that opened.
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

/// One entry, with the background `selection` when it is the selected one.
fn render_entry(
    line: gpui::Div,
    click: &Click,
    lines: &Rc<[Line]>,
    shown: &ShownEntry,
    theme: &crate::colors::Theme,
    selection: Option<Hsla>,
) -> gpui::Stateful<gpui::Div> {
    let text_color = theme.text(shown.dim);
    let hover = look::selection(theme, theme.window_background);
    let index = click.index;
    line.id(("sidebar-entry", index))
        .debug_selector(move || format!("sidebar-entry-{index}"))
        .cursor_pointer()
        .hover(move |line| line.bg(hover))
        .on_mouse_down(MouseButton::Left, click.handler(false))
        .on_mouse_down(MouseButton::Right, click.handler(false))
        .on_drag(
            DraggedEntry {
                index,
                lines: Rc::clone(lines),
                name: Arc::clone(&shown.text),
            },
            |entry, _, _, cx| cx.new(|_| entry.clone()),
        )
        .rounded(px(ENTRY_CORNER_RADIUS))
        .when_some(selection, gpui::Styled::bg)
        .text_color(look::hsla(text_color))
        .pl(px(ENTRY_PADDING + shown.depth as f32 * SIDEBAR_INDENT))
        .pr(px(ENTRY_PADDING))
        .gap(px(PART_GAP))
        .child(
            div()
                .flex_none()
                .text_color(look::hsla(theme.dim))
                .when(shown.is_folder, |mark| {
                    mark.debug_selector(move || format!("sidebar-arrow-{index}"))
                        .on_mouse_down(MouseButton::Left, click.handler(true))
                })
                .child(SharedString::from(&shown.mark)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(SharedString::from(&shown.text)),
        )
        .children(shown.lines.as_ref().map(|counts| {
            div()
                .flex_none()
                .flex()
                .gap(px(PART_GAP))
                .child(
                    div()
                        .text_color(look::hsla(theme.green()))
                        .child(SharedString::from(&counts.added)),
                )
                .child(
                    div()
                        .text_color(look::hsla(theme.red()))
                        .child(SharedString::from(&counts.removed)),
                )
        }))
}
