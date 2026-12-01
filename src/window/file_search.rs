//! The file search in a window, from `docs/design.md`, section "Find a file". This module is in
//! the shell.

use gpui::{AppContext, Context, Window};

use super::{ListOverGrid, RutaWindow};
use crate::actions::FindFile;
use crate::file_search_view::{FileSearchEvent, FileSearchView};
use crate::keyboard::Opener;
use crate::sidebar::Target;

impl RutaWindow {
    /// The file search, while it is open.
    #[cfg(test)]
    pub(crate) fn file_search(&self) -> Option<&gpui::Entity<FileSearchView>> {
        match &self.list {
            Some(ListOverGrid::FileSearch(overlay)) => Some(&overlay.view),
            Some(ListOverGrid::Palette(_)) | None => None,
        }
    }

    /// Opens the file search over the grid, on the root of the file tree and with the
    /// git-ignored files only when the tree shows them. The sidebar follows the focused
    /// terminal also while it is hidden, so this works either way.
    pub(super) fn find_file(&mut self, _: &FindFile, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = self.sidebar(cx);
        let Some(location) = sidebar.location().cloned() else {
            return;
        };
        let show_ignored = sidebar.show_ignored();
        let view = cx.new(|cx| FileSearchView::new(location, show_ignored, window, cx));
        let search = Self::open_overlay(
            view,
            window,
            cx,
            |this, event: &FileSearchEvent, window, cx| {
                this.list = None;
                match event {
                    FileSearchEvent::Open(path) => {
                        this.open_preview(
                            Target::File(path.clone()),
                            Opener::FileSearch,
                            window,
                            cx,
                        );
                    }
                    FileSearchEvent::Dismiss => this.focus_terminal(window, cx),
                }
            },
        );
        self.list = Some(ListOverGrid::FileSearch(search));
        cx.notify();
    }
}
