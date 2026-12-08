//! The file search in a window, from `docs/design.md`, section "Find a file". This module is in
//! the shell.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow};
use crate::file_search_view::{FileSearchEvent, FileSearchView};
use crate::keyboard::Opener;
use crate::sidebar::Target;

impl RutaWindow {
    /// The file search, while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn file_search(&self) -> Option<&gpui::Entity<FileSearchView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::FileSearch(subscribed) => Some(&subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::Settings(_)
            | OpenBox::ThemePicker(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// Opens the file search over the grid, on the root of the file tree and with the
    /// git-ignored files only when the tree shows them. The sidebar follows the focused
    /// terminal also while it is hidden, so this works either way.
    pub(super) fn find_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = self.sidebar(cx);
        let Some(location) = sidebar.location().cloned() else {
            return;
        };
        let show_ignored = sidebar.show_ignored();
        let returns_to = self.keyboard(window, cx);
        let view = cx.new(|cx| FileSearchView::new(location, show_ignored, window, cx));
        let search = Self::open_subscribed_view(
            view,
            window,
            cx,
            |this, event: &FileSearchEvent, window, cx| match event {
                FileSearchEvent::Open(path) => {
                    // The preview takes the keyboard, and its Esc gives it to the terminal
                    // (`docs/design.md`, Find a file).
                    this.over_grid = None;
                    this.open_preview(
                        Target::File(path.clone()),
                        None,
                        Opener::FileSearch,
                        window,
                        cx,
                    );
                }
                FileSearchEvent::Dismiss => this.close_box(window, cx),
            },
        );
        self.open_box(OpenBox::FileSearch(search), returns_to, cx);
    }
}
