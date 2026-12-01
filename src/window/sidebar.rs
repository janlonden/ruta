//! The sidebar in a window, the preview over the grid, and their commands, from
//! `docs/design.md`, section "Sidebar". This module is in the shell.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, Div, Entity, Focusable, FontWeight, IntoElement, MouseButton,
    SharedString, Subscription, Task, Window, div, prelude::*, px,
};

use super::{Overlay, RutaWindow};
use crate::actions::{
    CloseAllFolders, CopyPath, OpenInEditor, OpenWithDefaultApp, ShowChangesList, ShowFileTree,
    ShowIgnoredFiles, ShowInFileManager, ToggleSidebar,
};
use crate::editor;
use crate::keyboard::{self, Keyboard, Opener};
use crate::look::{self, GAP, SIDEBAR_WIDTH};
use crate::menu::Handoff;
use crate::preview_view::{PreviewEvent, PreviewView};
use crate::settings;
use crate::sidebar::{self, Sidebar, SidebarState, View};
use crate::sidebar_view::{SidebarEvent, SidebarView};

/// How often the window asks the focused terminal for its folder. Nothing signals a `cd`, so
/// the window polls it.
pub(crate) const FOLDER_INTERVAL: Duration = Duration::from_millis(250);

/// The handoffs of a test. GPUI's test platform has no file manager and no default apps, and
/// panics when asked, so a test records the handoff instead.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Handoffs(pub(crate) Vec<(Handoff, std::path::PathBuf)>);

#[cfg(test)]
impl gpui::Global for Handoffs {}

/// The sidebar of a window and the preview it opens.
pub(super) struct SidebarAndPreview {
    view: Entity<SidebarView>,
    /// Present while the preview is open.
    preview: Option<OpenPreview>,
    _sidebar_events: Subscription,
    /// The toolbar shows the sidebar's view, its number of changes and its folder.
    _sidebar_changes: Subscription,
    _folder_timer: Task<()>,
}

/// The preview while it is open.
struct OpenPreview {
    overlay: Overlay<PreviewView>,
    /// The list the preview opened from. The sidebar gets the keyboard back when the preview
    /// closes.
    opener: Opener,
}

impl SidebarAndPreview {
    /// The sidebar of a new window, which follows the focused terminal's folder.
    pub(super) fn new(window: &mut Window, cx: &mut Context<RutaWindow>) -> SidebarAndPreview {
        let view = cx.new(SidebarView::new);
        let sidebar_events =
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                SidebarEvent::Open(target) => {
                    this.open_preview(target.clone(), Opener::Sidebar, window, cx);
                }
                SidebarEvent::Clicked(target) => {
                    if this.preview().is_some() {
                        this.open_preview(target.clone(), Opener::Sidebar, window, cx);
                    }
                }
                SidebarEvent::Menu(position) => this.open_sidebar_menu(*position, window, cx),
                SidebarEvent::Leave => this.focus_terminal(window, cx),
            });
        let sidebar_changes = cx.observe(&view, |_, _, cx| cx.notify());
        let folder_timer = RutaWindow::every(
            FOLDER_INTERVAL,
            |this, _, cx| this.follow_focused_folder(cx),
            window,
            cx,
        );
        SidebarAndPreview {
            view,
            preview: None,
            _sidebar_events: sidebar_events,
            _sidebar_changes: sidebar_changes,
            _folder_timer: folder_timer,
        }
    }
}

impl RutaWindow {
    /// The view of the sidebar.
    pub(crate) fn sidebar_view(&self) -> &Entity<SidebarView> {
        &self.sidebar.view
    }

    /// The window with the sidebar hidden, so the grid takes the whole width.
    #[cfg(test)]
    pub(crate) fn without_sidebar(self, cx: &mut Context<Self>) -> Self {
        self.sidebar
            .view
            .update(cx, |view, cx| view.set_shown(false, cx));
        self
    }

    /// The sidebar's entries, selection and state, without the view around them.
    pub(crate) fn sidebar<'a>(&self, cx: &'a App) -> &'a Sidebar {
        self.sidebar.view.read(cx).sidebar()
    }

    /// Whether the sidebar is shown and which view it has.
    pub(crate) fn sidebar_state(&self, cx: &App) -> SidebarState {
        self.sidebar(cx).state()
    }

    /// The preview, while it is open.
    pub(crate) fn preview(&self) -> Option<&Entity<PreviewView>> {
        self.sidebar.preview.as_ref().map(|open| &open.overlay.view)
    }

    /// Moves the sidebar to the folder of the focused terminal's foreground process.
    pub(super) fn follow_focused_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.focused_folder(cx) else {
            return;
        };
        self.sidebar
            .view
            .update(cx, |view, cx| view.follow(folder, cx));
    }

    /// Whether the sidebar has the keyboard.
    pub(super) fn sidebar_has_keyboard(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.sidebar
            .view
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    /// The part of the window that has the keyboard.
    pub(super) fn keyboard(&self, window: &Window, cx: &Context<Self>) -> Keyboard {
        if self.preview_has_keyboard(window, cx) {
            Keyboard::Preview
        } else if self.sidebar_has_keyboard(window, cx) {
            Keyboard::Sidebar
        } else {
            Keyboard::Grid
        }
    }

    /// Whether the preview or its read-only editor has the keyboard.
    pub(super) fn preview_has_keyboard(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.preview()
            .is_some_and(|view| view.read(cx).focus_handle(cx).contains_focused(window, cx))
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        let shown = !self.sidebar_state(cx).shown;
        self.sidebar
            .view
            .update(cx, |view, cx| view.set_shown(shown, cx));
        if keyboard::leaves_hidden_sidebar(self.keyboard(window, cx), shown) {
            self.focus_terminal(window, cx);
        }
        cx.notify();
    }

    /// Shows the sidebar with `wanted` and gives it the keyboard. When that view has the
    /// keyboard already, it does nothing, so the folder, the selection and the scroll stay
    /// where the user left them.
    fn show_view(&mut self, wanted: View, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.sidebar_state(cx).view;
        if keyboard::view_has_keyboard(self.keyboard(window, cx), current, wanted) {
            return;
        }
        self.follow_focused_folder(cx);
        self.sidebar.view.update(cx, |view, cx| {
            view.set_shown(true, cx);
            view.switch_to(wanted, cx);
            view.take_keyboard(window, cx);
        });
        cx.notify();
    }

    /// Gives the keyboard to the shown sidebar. It skips `take_keyboard`, so the view, the
    /// selection and the scroll stay where the user left them.
    pub(super) fn focus_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar
            .view
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    fn show_file_tree(&mut self, _: &ShowFileTree, window: &mut Window, cx: &mut Context<Self>) {
        self.show_view(View::FileTree, window, cx);
    }

    fn show_changes_list(
        &mut self,
        _: &ShowChangesList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_view(View::ChangesList, window, cx);
    }

    fn show_ignored_files(&mut self, _: &ShowIgnoredFiles, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.view.update(cx, SidebarView::toggle_ignored);
    }

    fn close_all_folders(&mut self, _: &CloseAllFolders, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.view.update(cx, SidebarView::close_all_folders);
    }

    /// The root of the file tree, once the sidebar has found it.
    fn root(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        self.sidebar(cx)
            .location()
            .map(|location| location.root.clone())
    }

    /// Opens the preview of `target` over the grid. `opener` says where the keyboard goes when
    /// it closes.
    pub(super) fn open_preview(
        &mut self,
        target: crate::sidebar::Target,
        opener: Opener,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.root(cx) else {
            return;
        };
        let view = cx.new(|cx| PreviewView::new(target, &root, window, cx));
        let overlay = Self::open_overlay(
            view,
            window,
            cx,
            |this, event: &PreviewEvent, window, cx| match event {
                PreviewEvent::Close => this.close_preview(window, cx),
            },
        );
        self.sidebar.preview = Some(OpenPreview { overlay, opener });
        cx.notify();
    }

    /// Closes the preview and gives the keyboard back to where the preview opened from.
    fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.sidebar.preview.take() else {
            return;
        };
        let shown = self.sidebar_state(cx).shown;
        match keyboard::after_preview(shown, open.opener) {
            Keyboard::Sidebar => self
                .sidebar
                .view
                .update(cx, |view, cx| view.take_keyboard(window, cx)),
            Keyboard::Grid | Keyboard::Preview => self.focus_terminal(window, cx),
        }
        cx.notify();
    }

    /// The file in the preview, or the selected entry of the sidebar.
    fn current_path(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        match &self.sidebar.preview {
            Some(open) => Some(open.overlay.view.read(cx).path().to_path_buf()),
            None => self.sidebar.view.read(cx).selected_path(),
        }
    }

    fn copy_path(&mut self, _: &CopyPath, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path(cx) {
            Self::copy_path_of(&path, cx);
        }
    }

    /// Puts `path` on the clipboard.
    pub(super) fn copy_path_of(path: &std::path::Path, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
    }

    /// Hands the file in the preview, or the selected entry of the sidebar, to the system.
    fn hand_off_current(&mut self, kind: Handoff, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path(cx) {
            hand_off(kind, &path, cx);
        }
    }

    /// Types the editor command and the path into a new terminal, as `editor::open_in_editor`
    /// gives them.
    fn open_in_editor(&mut self, _: &OpenInEditor, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path(cx) {
            self.open_in_editor_at(&path, window, cx);
        }
    }

    /// Opens `path` in the editor in a new terminal that starts in the root of the file tree.
    pub(super) fn open_in_editor_at(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        self.open_in_editor_from(root.as_deref(), path, window, cx);
    }

    /// Opens `path` in the editor in a new terminal that starts in `root`, or in the file's
    /// folder when `root` is `None`.
    pub(super) fn open_in_editor_from(
        &mut self,
        root: Option<&std::path::Path>,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = settings::config(cx).editor.as_deref();
        let (folder, line) = editor::open_in_editor(editor, root, path);
        self.sidebar.preview = None;
        let Some(id) = self.open_terminal(&folder, window, cx) else {
            return;
        };
        if let Some(view) = self.terminal(id) {
            view.read(cx).pty().write(line.into_bytes());
        }
    }

    /// Adds the handlers of the sidebar's commands to the window's root element.
    pub(super) fn on_sidebar_actions(root: Div, cx: &Context<Self>) -> Div {
        root.on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::show_file_tree))
            .on_action(cx.listener(Self::show_changes_list))
            .on_action(cx.listener(Self::show_ignored_files))
            .on_action(cx.listener(Self::close_all_folders))
            .on_action(cx.listener(Self::copy_path))
            .on_action(cx.listener(Self::open_in_editor))
            .on_action(cx.listener(|this, _: &ShowInFileManager, _, cx| {
                this.hand_off_current(Handoff::ShowInFileManager, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenWithDefaultApp, _, cx| {
                this.hand_off_current(Handoff::OpenWithDefaultApp, cx);
            }))
    }

    /// The sidebar, or `None` while it is hidden.
    pub(super) fn render_sidebar(&self, cx: &App) -> Option<impl IntoElement> {
        self.sidebar_state(cx).shown.then(|| {
            div()
                .flex_none()
                .w(px(look::scaled(SIDEBAR_WIDTH, cx)))
                .h_full()
                .child(self.sidebar.view.clone())
        })
    }

    /// The sidebar's two labels, which the toolbar shows above the sidebar: "Files", and
    /// "Changes" with the number of changed files. The current view's label has the text
    /// color and the other is dim. A click on the other label switches to its view.
    pub(super) fn render_sidebar_labels(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let theme = look::theme(cx).clone();
        let sidebar = self.sidebar(cx);
        let current = sidebar.view();
        let labels = [
            (
                View::FileTree,
                SharedString::new_static("Files"),
                "sidebar-label-files",
            ),
            (
                View::ChangesList,
                SharedString::from(sidebar.changes_label()),
                "sidebar-label-changes",
            ),
        ];
        labels
            .into_iter()
            .map(|(view, text, selector)| {
                let is_current = view == current;
                let color = theme.text(!is_current);
                div()
                    .flex_none()
                    .cursor_pointer()
                    .debug_selector(|| selector.into())
                    .text_color(look::hsla(color))
                    .when(is_current, |label| label.font_weight(FontWeight::MEDIUM))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            // The toolbar under the label would start to move the window.
                            cx.stop_propagation();
                            this.sidebar
                                .view
                                .update(cx, |sidebar, cx| sidebar.switch_to(view, cx));
                        }),
                    )
                    .child(text)
            })
            .collect()
    }

    /// The folder of the focused terminal as the toolbar shows it, with `~` for the home
    /// folder.
    pub(super) fn focused_folder_label(&self, cx: &App) -> Option<String> {
        let folder = self.sidebar.view.read(cx).folder()?;
        Some(sidebar::folder_label(folder, &super::home_folder()))
    }

    /// The branch of the focused terminal's repo, which the toolbar shows after the folder.
    pub(super) fn branch_label<'a>(&self, cx: &'a App) -> Option<&'a Arc<str>> {
        self.sidebar(cx).branch()
    }

    /// The preview, over the whole grid. The window's background under it hides the terminals
    /// in the gap around the preview.
    pub(super) fn render_preview(&self, cx: &App) -> Option<impl IntoElement> {
        let overlay = &self.sidebar.preview.as_ref()?.overlay;
        Some(
            div()
                .absolute()
                .inset_0()
                .p(px(GAP))
                .bg(look::hsla(look::theme(cx).window_background))
                .occlude()
                .child(overlay.view.clone()),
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
