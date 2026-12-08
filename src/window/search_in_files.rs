//! The search in files in a window, from `docs/design.md`, section "Search in files". This
//! module is in the shell.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow};
use crate::keyboard::Opener;
use crate::position::Position;
use crate::search_in_files_view::{SearchInFilesEvent, SearchInFilesView};
use crate::sidebar::Target;

impl RutaWindow {
    /// The search in files, while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn search_in_files(&self) -> Option<&gpui::Entity<SearchInFilesView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::SearchInFiles(subscribed) => Some(&subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_) => None,
        }
    }

    /// Opens the search in files over the grid, on the root of the file tree and with the
    /// git-ignored files only when the tree shows them, as the file search does.
    pub(super) fn open_search_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = self.sidebar(cx);
        let Some(location) = sidebar.location().cloned() else {
            return;
        };
        let show_ignored = sidebar.show_ignored();
        let returns_to = self.keyboard(window, cx);
        let view = cx.new(|cx| SearchInFilesView::new(location, show_ignored, window, cx));
        let search = Self::open_subscribed_view(
            view,
            window,
            cx,
            |this, event: &SearchInFilesEvent, window, cx| match event {
                SearchInFilesEvent::Open { path, line } => {
                    // The preview takes the keyboard, and its Esc gives it to the terminal
                    // (`docs/design.md`, Search in files).
                    this.over_grid = None;
                    let at = Position {
                        line: *line,
                        column: None,
                    };
                    this.open_preview(
                        Target::File(path.clone()),
                        Some(at),
                        Opener::SearchInFiles,
                        window,
                        cx,
                    );
                }
                SearchInFilesEvent::Dismiss => this.close_box(window, cx),
            },
        );
        self.open_box(OpenBox::SearchInFiles(search), returns_to, cx);
    }
}
