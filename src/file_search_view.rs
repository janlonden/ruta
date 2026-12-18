//! The file search over the grid, from `docs/design.md`, section "Find a file". This module is
//! in the shell. The view reads the files off the main thread, adds them as they arrive, and
//! emits the file that Enter picks, which the window shows in the preview.

use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, SharedString, Task,
    Window, prelude::*,
};

use crate::cancel::{self, Cancel};
use crate::file_search::{self, FileSearch, Files, LIMIT, Reading};
use crate::git::Location;
use crate::list::{Scroll, shown_rows};
use crate::list_view::{ListEmitter, QueryField, chosen_on_click, with_list_keys, with_wheel};
use crate::list_view::{folder_cell, frame, name_and_folder, name_cell, row};
use crate::look::{self, ROW_HEIGHT};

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
    /// Ends the reading of the files when the view is dropped.
    _cancel: Cancel,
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
        let (cancel, token) = cancel::new();
        let find = cx.background_spawn(async move {
            file_search::find(
                &location,
                show_ignored,
                Files::Every,
                LIMIT,
                &token,
                |batch| sender.unbounded_send(batch).is_ok(),
            )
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
            _cancel: cancel,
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

impl ListEmitter for FileSearchView {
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let selected = self.search.selected_index();
        let rows = shown_rows(self.search.matches(), self.search.shown())
            .map(|(index, path)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let folder = path.parent().unwrap_or(Path::new("")).display();
                row(index, Some(index) == selected, &theme, cx)
                    .debug_selector(move || format!("file-search-row-{index}"))
                    .justify_start()
                    .map(|row| chosen_on_click(row, path.to_path_buf(), cx))
                    .child(name_and_folder(
                        name_cell(name.into_owned())
                            .debug_selector(move || format!("file-search-name-{index}")),
                        folder_cell(folder.to_string(), &theme).map(|folder| {
                            folder.debug_selector(move || format!("file-search-folder-{index}"))
                        }),
                    ))
            })
            .collect();
        let note = self.search.note(self.reading);
        frame(
            &self.query,
            None,
            rows,
            note.map(SharedString::from),
            &theme,
            window,
            cx,
        )
        .map(|search| with_list_keys(search, cx))
        .map(|search| with_wheel(search, ROW_HEIGHT, cx))
    }
}
