//! The file search over the grid, from `docs/design.md`, section "Find a file". This module is
//! in the shell. The view reads the files off the main thread, adds them as they arrive, and
//! emits the file that Enter picks, which the window shows in the preview.

use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Task, Window, div,
    prelude::*,
};

use crate::file_search::{self, FileSearch, LIMIT, Reading};
use crate::git::Location;
use crate::list::first_visible;
use crate::list_view::{ListView, QueryField, chosen_on_click, with_list_keys};
use crate::list_view::{VISIBLE_ROWS, frame, row};
use crate::look;

/// What the file search asks of the window.
pub(crate) enum FileSearchEvent {
    /// Opens the file at this absolute path.
    Open(PathBuf),
    Dismiss,
}

/// The file search over the grid, with the reading of the files behind it.
pub(crate) struct FileSearchView {
    search: FileSearch,
    root: PathBuf,
    reading: Reading,
    query: QueryField,
    _finding: Task<()>,
}

impl EventEmitter<FileSearchEvent> for FileSearchView {}

impl FileSearchView {
    /// A search of the files that the file tree of `location` shows.
    pub(crate) fn new(
        location: Location,
        show_ignored: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = location.root.clone();
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        // Dropping the view drops the receiver, and the next batch then stops `find`.
        let find = cx.background_spawn(async move {
            file_search::find(&location, show_ignored, LIMIT, |batch| {
                sender.unbounded_send(batch).is_ok()
            })
        });
        let finding = cx.spawn(async move |this, cx| {
            while let Some(mut batch) = receiver.next().await {
                // Batches that queued up while the list was drawn go in together.
                while let Ok(more) = receiver.try_recv() {
                    batch.extend(more);
                }
                let added = this.update(cx, |this, cx| {
                    this.change(|search| search.with_files(batch));
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
            let limited = find.await;
            // The update fails only once the search is closed, and then no one reads the note.
            this.update(cx, |this, cx| {
                this.reading = Reading::ended(limited);
                cx.notify();
            })
            .ok();
        });
        let query = QueryField::new("Find a file", window, cx);
        FileSearchView {
            search: FileSearch::default(),
            root,
            reading: Reading::Running,
            query,
            _finding: finding,
        }
    }

    /// The search with its query, its matches and its selection.
    #[cfg(all(test, unix))]
    pub(crate) fn search(&self) -> &FileSearch {
        &self.search
    }

    /// The query field.
    #[cfg(all(test, unix))]
    pub(crate) fn query(&self) -> &QueryField {
        &self.query
    }

    /// Replaces the search with what `change` makes of it.
    fn change(&mut self, change: impl FnOnce(FileSearch) -> FileSearch) {
        self.search = change(std::mem::take(&mut self.search));
    }
}

impl ListView for FileSearchView {
    type List = FileSearch;
    type Event = FileSearchEvent;

    fn list_mut(&mut self) -> &mut FileSearch {
        &mut self.search
    }

    fn chosen(&self, path: PathBuf) -> FileSearchEvent {
        FileSearchEvent::Open(self.root.join(path))
    }

    fn dismissed(&self) -> FileSearchEvent {
        FileSearchEvent::Dismiss
    }
}

/// The file search's keyboard is its query field.
impl Focusable for FileSearchView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for FileSearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let selected = self.search.selected_index();
        let count = self.search.matches().len();
        let rows = self
            .search
            .matches()
            .enumerate()
            .skip(first_visible(selected.unwrap_or(0), count, VISIBLE_ROWS))
            .take(VISIBLE_ROWS)
            .map(|(index, path)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let folder = path.parent().unwrap_or(Path::new("")).display();
                row(index, Some(index) == selected, &theme, cx)
                    .debug_selector(move || format!("file-search-row-{index}"))
                    .justify_start()
                    .map(|row| chosen_on_click(row, path.to_path_buf(), cx))
                    .child(div().flex_none().child(name.into_owned()))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(look::hsla(theme.dim))
                            .child(folder.to_string()),
                    )
            })
            .collect();
        let note = self.search.note(self.reading);
        frame(&self.query, rows, note.as_deref(), &theme, cx)
            .map(|search| with_list_keys(search, cx))
    }
}
