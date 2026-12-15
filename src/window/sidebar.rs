//! The sidebar in a window, the preview over the grid, and their commands, from
//! `docs/design.md`, section "Sidebar". This module is in the shell.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, Div, Entity, Focusable, FontWeight, IntoElement, MouseButton,
    SharedString, Subscription, Window, container_query, div, prelude::*, px,
};

use super::RutaWindow;
use crate::command::{Command, Platform};
use crate::editor;
use crate::keyboard;
use crate::look::{
    self, CURRENT_VIEW_LABEL_WEIGHT, PADDING, PREVIEW_BAR_HEIGHT, SHEET_WIDTH, TEXT_WEIGHT,
    VEIL_OPACITY,
};
use crate::menu::Handoff;
use crate::over_grid::{Opener, Transition};
use crate::position::Position;
use crate::preview::SheetRoom;
use crate::preview_view::{PreviewEvent, PreviewView};
use crate::settings;
use crate::sidebar::{self, Sidebar, SidebarState, View};
use crate::sidebar_listing::{Listed, SidebarListing};
use crate::sidebar_view::{SidebarEvent, SidebarView};

/// How often the window asks the process probe for the focused terminal's folder between two
/// rounds of the status poll, unless the folder poll rests. A command in the foreground can
/// change its folder without a word, so the window polls it. The status poll asks for every
/// terminal's whole answer half as often, which would slow the sidebar's reaction to a `cd`, so
/// the sidebar asks for one folder on its own.
pub(super) const FOLDER_INTERVAL: Duration = Duration::from_millis(250);

/// The handoffs of a test. GPUI's test platform has no file manager and no default apps, and
/// panics when asked, so a test records the handoff instead.
#[cfg(test)]
#[derive(Default)]
pub(super) struct Handoffs(pub(super) Vec<(Handoff, std::path::PathBuf)>);

#[cfg(test)]
impl gpui::Global for Handoffs {}

/// The sidebar of a window.
pub(super) struct WindowSidebar {
    listing: Entity<SidebarListing>,
    view: Entity<SidebarView>,
    _sidebar_events: Subscription,
    /// The toolbar shows the sidebar's view, its number of changes and its folder.
    _sidebar_changes: Subscription,
    _listings: Subscription,
}

/// The toolbar's label of the file tree.
pub(super) const FILES_LABEL: &str = "Files";

/// One of the sidebar's two labels in the toolbar.
pub(super) struct SidebarLabel {
    /// The view that a click on the label switches to.
    view: View,
    pub(super) text: SharedString,
    selector: &'static str,
    is_current: bool,
}

impl SidebarLabel {
    /// The current view's label has medium weight.
    pub(super) fn weight(&self) -> FontWeight {
        if self.is_current {
            CURRENT_VIEW_LABEL_WEIGHT
        } else {
            TEXT_WEIGHT
        }
    }
}

impl WindowSidebar {
    /// The sidebar of a new window, which follows the focused terminal's folder.
    pub(super) fn new(window: &mut Window, cx: &mut Context<RutaWindow>) -> WindowSidebar {
        let listing = cx.new(|_| SidebarListing::new());
        let view = cx.new(|cx| SidebarView::new(listing.clone(), cx));
        let sidebar_events =
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                SidebarEvent::Open(target) => {
                    this.open_preview(target.clone(), None, Opener::Sidebar, window, cx);
                }
                SidebarEvent::Clicked(target) => {
                    if this.preview().is_some() {
                        this.open_preview(target.clone(), None, Opener::Sidebar, window, cx);
                    }
                }
                SidebarEvent::Menu(position) => this.open_sidebar_menu(*position, window, cx),
                SidebarEvent::Leave => this.leave_sidebar(window, cx),
            });
        let sidebar_changes = cx.observe(&view, |_, _, cx| cx.notify());
        let listings = cx.subscribe_in(&listing, window, |this, _, _: &Listed, window, cx| {
            if let Some(preview) = this.preview().cloned() {
                preview.update(cx, |preview, cx| preview.refresh_change(window, cx));
            }
        });
        WindowSidebar {
            listing,
            view,
            _sidebar_events: sidebar_events,
            _sidebar_changes: sidebar_changes,
            _listings: listings,
        }
    }
}

impl RutaWindow {
    /// The view of the sidebar.
    #[cfg(all(test, unix))]
    pub(super) fn sidebar_view(&self) -> &Entity<SidebarView> {
        &self.sidebar.view
    }

    /// What the sidebar lists, and the folder it follows.
    pub(super) fn sidebar_listing(&self) -> &Entity<SidebarListing> {
        &self.sidebar.listing
    }

    /// Changes the sidebar's entries, selection or state as `change` says.
    pub(super) fn change_sidebar(
        &mut self,
        change: impl FnOnce(Sidebar) -> Sidebar,
        cx: &mut Context<Self>,
    ) {
        self.sidebar
            .listing
            .update(cx, |listing, cx| listing.change(change, cx));
    }

    /// The window with the sidebar hidden, so the grid takes the whole width.
    #[cfg(all(test, unix))]
    pub(super) fn without_sidebar(mut self, cx: &mut Context<Self>) -> Self {
        self.change_sidebar(|sidebar| sidebar.set_shown(false), cx);
        self
    }

    /// The sidebar's entries, selection and state, without the view around them.
    pub(super) fn sidebar<'a>(&self, cx: &'a App) -> &'a Sidebar {
        self.sidebar.listing.read(cx).sidebar()
    }

    /// Whether the sidebar is shown and which view it has.
    pub(crate) fn sidebar_state(&self, cx: &App) -> SidebarState {
        self.sidebar(cx).state()
    }

    /// The number of changed files that the changes list shows.
    #[cfg(test)]
    pub(crate) fn changed_files(&self, cx: &App) -> usize {
        self.sidebar(cx).changed_files()
    }

    /// How the diff in the preview shows, or `None` while the preview shows no diff.
    #[cfg(test)]
    pub(crate) fn diff_form(&self, cx: &App) -> Option<crate::preview::DiffForm> {
        self.preview()?.read(cx).diff_form(cx)
    }

    /// The preview, while it is open.
    pub(super) fn preview(&self) -> Option<&Entity<PreviewView>> {
        self.over_grid.preview().map(|open| &open.view)
    }

    /// Moves the sidebar to the focused terminal's folder: the one its shell reported last
    /// while the folder poll rests, else its foreground process's, or on Windows the one its
    /// shell last reported (ADR 0005).
    pub(super) fn follow_focused_folder(&mut self, cx: &mut Context<Self>) {
        let folder = if self.focused_folder_poll_rests(cx) {
            self.focused_view()
                .and_then(|view| view.read(cx).pty().reported_folder())
        } else {
            self.focused_folder(cx)
        };
        if let Some(folder) = folder {
            self.follow_folder(folder, cx);
        }
    }

    /// Moves the sidebar to `folder`.
    pub(super) fn follow_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.sidebar
            .listing
            .update(cx, |listing, cx| listing.follow(folder, cx));
    }

    /// Whether the sidebar has the keyboard.
    pub(super) fn sidebar_has_keyboard(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.sidebar
            .view
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    /// Whether the preview or its read-only editor has the keyboard.
    pub(super) fn preview_has_keyboard(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.preview()
            .is_some_and(|view| view.read(cx).focus_handle(cx).contains_focused(window, cx))
    }

    /// Shows the sidebar, or hides it and gives the keyboard to the focused terminal when the
    /// sidebar had it.
    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = !self.sidebar_state(cx).shown;
        self.change_sidebar(|sidebar| sidebar.set_shown(shown), cx);
        if keyboard::leaves_hidden_sidebar(self.keyboard(window, cx), shown) {
            self.focus_terminal(window, cx);
        }
        cx.notify();
    }

    /// Shows the sidebar with `wanted` and gives it the keyboard. When that view has the
    /// keyboard already, it does nothing, so the folder, the selection and the scroll stay
    /// where the user left them.
    pub(super) fn show_view(&mut self, wanted: View, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.sidebar_state(cx).view;
        if keyboard::view_has_keyboard(self.keyboard(window, cx), current, wanted) {
            return;
        }
        self.follow_focused_folder(cx);
        self.change_sidebar(|sidebar| sidebar.set_shown(true).switch_to(wanted), cx);
        self.sidebar
            .view
            .update(cx, |view, cx| view.take_keyboard(window, cx));
        cx.notify();
    }

    /// Gives the keyboard from the sidebar to the focused terminal. An open preview closes
    /// first, because it would stay drawn over the grid without the keyboard.
    fn leave_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::Command(Command::SidebarLeave), window, cx);
        self.focus_terminal(window, cx);
    }

    /// Gives the keyboard to the shown sidebar, with its first entry selected when none is.
    pub(super) fn sidebar_takes_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar
            .view
            .update(cx, |view, cx| view.take_keyboard(window, cx));
        cx.notify();
    }

    /// Gives the keyboard to the shown sidebar. It skips `take_keyboard`, so a sidebar with no
    /// selection doesn't get its first entry selected.
    pub(super) fn focus_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar
            .view
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    /// The root of the file tree, once the sidebar has found it.
    fn root(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        self.sidebar(cx)
            .location()
            .map(|location| location.root.clone())
    }

    /// Opens the preview of `target` over the grid, at the line of `at` when a link names one.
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

    /// The file in the preview, or the selected entry of the sidebar.
    fn current_path(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        match self.preview() {
            Some(preview) => Some(preview.read(cx).path().to_path_buf()),
            None => self.sidebar(cx).selected_path(),
        }
    }

    /// Puts the path of the file in the preview, or of the selected entry of the sidebar, on
    /// the clipboard.
    pub(super) fn copy_current_path(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path(cx) {
            Self::copy_path_of(&path, cx);
        }
    }

    /// Puts `path` on the clipboard.
    pub(super) fn copy_path_of(path: &std::path::Path, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
    }

    /// Hands the file in the preview, or the selected entry of the sidebar, to the system.
    pub(super) fn hand_off_current(&mut self, kind: Handoff, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path(cx) {
            hand_off(kind, &path, cx);
        }
    }

    /// Opens a terminal in the folder of the selected entry of the sidebar, as
    /// `Sidebar::selected_folder_path` gives it.
    pub(super) fn new_terminal_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.sidebar(cx).selected_folder_path() {
            self.new_terminal_in(&folder, window, cx);
        }
    }

    /// Types the editor command and the path into a new terminal, as `editor::line` gives
    /// them, with the line and the column that the preview marks.
    pub(super) fn open_current_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current_path(cx) else {
            return;
        };
        let at = self
            .preview()
            .and_then(|preview| preview.read(cx).marked_at());
        let root = self.root(cx);
        self.open_in_editor_from(root.as_deref(), &path, at, window, cx);
    }

    /// Opens `path` in the editor in a new terminal that starts in the root of the file tree.
    pub(super) fn open_in_editor_at(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        self.open_in_editor_from(root.as_deref(), path, None, window, cx);
    }

    /// Opens `path` in the editor at `at` in a new terminal that starts in `root`, or in the
    /// file's folder when `root` is `None`.
    pub(super) fn open_in_editor_from(
        &mut self,
        root: Option<&std::path::Path>,
        path: &std::path::Path,
        at: Option<Position>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A refused split leaves the keyboard where it is, so the preview stays open with it.
        if !self.has_room_to_open_terminal(window, cx) {
            return;
        }
        let Some(id) = self.open_terminal(&editor::folder(root, path), window, cx) else {
            return;
        };
        let Some(view) = self.terminal(id) else {
            return;
        };
        let default = super::default_editor();
        let editor = settings::config(cx).editor.as_deref().unwrap_or(&default);
        let view = view.read(cx);
        view.pty().write(
            editor::line(editor, path, at, view.shell_kind(), Platform::current()).into_bytes(),
        );
    }

    /// The sidebar `width` pixels wide, or `None` while it is hidden.
    pub(super) fn render_sidebar(&self, width: f32, cx: &App) -> Option<impl IntoElement> {
        self.sidebar_state(cx).shown.then(|| {
            div()
                .flex_none()
                .debug_selector(|| "sidebar".into())
                .w(px(width))
                .h_full()
                .child(self.sidebar.view.clone())
        })
    }

    /// The sidebar's two labels, which the toolbar shows above the sidebar: "Files", and
    /// "Changes" with the number of changed files.
    pub(super) fn sidebar_labels(&self, cx: &App) -> [SidebarLabel; 2] {
        let sidebar = self.sidebar(cx);
        let current = sidebar.view();
        [
            SidebarLabel {
                view: View::FileTree,
                text: SharedString::new_static(FILES_LABEL),
                selector: "sidebar-label-files",
                is_current: current == View::FileTree,
            },
            SidebarLabel {
                view: View::ChangesList,
                text: SharedString::from(sidebar.changes_label()),
                selector: "sidebar-label-changes",
                is_current: current == View::ChangesList,
            },
        ]
    }

    /// The sidebar's two labels as the toolbar draws them. The current view's label has the
    /// text color and the other is dim. A click on the other label switches to its view.
    pub(super) fn render_sidebar_labels(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let theme = look::theme(cx).clone();
        self.sidebar_labels(cx)
            .into_iter()
            .map(|label| {
                let SidebarLabel {
                    view,
                    selector,
                    is_current,
                    ..
                } = label;
                let color = theme.text(!is_current);
                div()
                    .flex_none()
                    .cursor_pointer()
                    .debug_selector(|| selector.into())
                    .text_color(look::hsla(color))
                    .font_weight(label.weight())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            // The toolbar under the label would start to move the window.
                            cx.stop_propagation();
                            this.change_sidebar(|sidebar| sidebar.switch_to(view), cx);
                        }),
                    )
                    .child(label.text)
            })
            .collect()
    }

    /// The folder of the focused terminal as the toolbar shows it, with `~` for the home
    /// folder.
    pub(super) fn focused_folder_label(&self, cx: &App) -> Option<String> {
        let folder = self.sidebar.listing.read(cx).folder()?;
        Some(sidebar::folder_label(
            folder,
            &super::home_folder(),
            Platform::current(),
        ))
    }

    /// The branch of the focused terminal's repo, which the toolbar shows after the folder.
    pub(super) fn branch_label<'a>(&self, cx: &'a App) -> Option<&'a Arc<str>> {
        self.sidebar(cx).branch()
    }

    /// The preview's sheet in the middle of the grid, over a veil that lets the terminals show
    /// through and takes their clicks (`docs/design.md`, Look). A click on the veil closes the
    /// preview, as Esc does. The sheet's width depends on the room inside the veil's margins,
    /// so the sheet is laid out once GPUI knows that room.
    pub(super) fn render_preview(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let view = self.preview()?.clone();
        let buttons = [MouseButton::Left];
        let room = container_query(move |room, window, cx| {
            // An update and not a read, because the decode of an image needs the app mutably.
            let fit = view.update(cx, |view, cx| view.sheet_fit(window, cx));
            let width = SheetRoom {
                usual: look::scaled(SHEET_WIDTH, cx),
                widest: f32::from(room.width),
                body_height: f32::from(room.height)
                    - look::scaled(PREVIEW_BAR_HEIGHT, cx)
                    - look::scaled(PREVIEW_BAR_HEIGHT, cx),
                body_padding: PADDING,
            }
            .sheet_width(fit);
            let sheet = look::sheet(cx)
                .debug_selector(|| "preview-sheet".into())
                .h_full()
                .w(px(width))
                .child(view);
            div()
                .size_full()
                .flex()
                .justify_center()
                .child(super::keeps_presses(sheet, &buttons))
        });
        let veil = look::hsla(look::theme(cx).window_background).opacity(VEIL_OPACITY);
        Some(
            Self::sheet_layer(&buttons, Self::close_preview, cx)
                .bg(veil)
                .child(room),
        )
    }
}

/// Hands `path` to the system. A path that no longer exists reaches the system too, which
/// then shows or opens nothing.
#[cfg(not(test))]
pub(super) fn hand_off(kind: Handoff, path: &std::path::Path, cx: &mut App) {
    match kind {
        Handoff::ShowInFileManager => cx.reveal_path(path),
        Handoff::OpenWithDefaultApp => cx.open_with_system(path),
    }
}

/// Records the handoff in `Handoffs`, because the test platform panics when asked.
#[cfg(test)]
pub(super) fn hand_off(kind: Handoff, path: &std::path::Path, cx: &mut App) {
    cx.default_global::<Handoffs>()
        .0
        .push((kind, path.to_path_buf()));
}
