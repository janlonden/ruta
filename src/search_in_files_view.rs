//! The search in files over the grid, from `docs/design.md`, section "Search in files". This
//! module is in the shell. The view searches again off the main thread for each change of its
//! query, adds the lines as they arrive, and emits the line that Enter picks, which the window
//! shows in the preview.

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, HighlightStyle, IntoElement,
    Render, SharedString, StyledText, Task, Window, div, prelude::*, px,
};

use crate::cancel::{self, Cancel, Token};
use crate::colors::Theme;
use crate::file_search::Reading;
use crate::git::Location;
use crate::list_view::{
    ListView, QueryField, chosen_on_click, frame, row, unselectable_row, with_list_keys, with_wheel,
};
use crate::look::{self, NAME_FOLDER_GAP};
use crate::position::Position;
use crate::search_in_files::{self, Hit, PlainQuery, Row, SearchInFiles};

/// What the search in files asks of the window.
pub(crate) enum SearchInFilesEvent {
    /// Opens the file at this absolute path at this place.
    Open {
        path: PathBuf,
        at: Position,
    },
    Dismiss,
}

/// The search in files over the grid, with the search behind it.
pub(crate) struct SearchInFilesView {
    search: SearchInFiles,
    location: Location,
    show_ignored: bool,
    reading: Reading,
    query: QueryField,
    /// The search for the current query, which adds the lines as they arrive.
    finding: Task<()>,
    /// Ends the search for the current query when it is dropped, also a search that finds
    /// nothing and so never learns that no one reads its lines.
    cancel: Option<Cancel>,
}

impl EventEmitter<SearchInFilesEvent> for SearchInFilesView {}

impl SearchInFilesView {
    /// A search in the files that the file tree of `location` shows, with an empty query.
    pub(crate) fn new(
        location: Location,
        show_ignored: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = QueryField::with_changes(
            "Search in files",
            |view: &mut Self, text, cx| view.search_for(text, cx),
            window,
            cx,
        );
        SearchInFilesView {
            search: SearchInFiles::default(),
            location,
            show_ignored,
            reading: Reading::Done,
            query,
            finding: Task::ready(()),
            cancel: None,
        }
    }

    /// The search with its query, its lines and its selection.
    #[cfg(all(test, unix))]
    pub(crate) fn search(&self) -> &SearchInFiles {
        &self.search
    }

    /// Starts over with the query `text`, and ends the search for the old one.
    fn search_for(&mut self, text: &str, cx: &mut Context<Self>) {
        let query = PlainQuery::new(text);
        self.search = SearchInFiles::new(query.clone());
        (self.reading, self.finding, self.cancel) = match query {
            Some(query) => {
                let (cancel, token) = cancel::new();
                (Reading::Running, self.find(query, token, cx), Some(cancel))
            }
            None => (Reading::Done, Task::ready(()), None),
        };
        cx.notify();
    }

    /// Searches for `query` off the main thread and adds the lines as they arrive.
    fn find(&self, query: PlainQuery, token: Token, cx: &mut Context<Self>) -> Task<()> {
        let location = self.location.clone();
        let show_ignored = self.show_ignored;
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        let find = cx.background_spawn(async move {
            search_in_files::find(&location, show_ignored, &query, &token, |found| {
                sender.unbounded_send(found).is_ok()
            })
        });
        cx.spawn(async move |this, cx| {
            while let Some(found) = receiver.next().await {
                // The lines that queued up while the list was drawn go in together.
                let mut batch = vec![found];
                while let Ok(more) = receiver.try_recv() {
                    batch.push(more);
                }
                let added = this.update(cx, |this, cx| {
                    this.search = std::mem::take(&mut this.search).with_hits(batch);
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
            let limited = find.await;
            // The update fails only once the search is closed, and then no one reads the count.
            this.update(cx, |this, cx| {
                this.reading = Reading::ended(limited);
                cx.notify();
            })
            .ok();
        })
    }
}

impl ListView for SearchInFilesView {
    type List = SearchInFiles;
    type Event = SearchInFilesEvent;

    fn list_mut(&mut self) -> &mut SearchInFiles {
        &mut self.search
    }

    fn chosen(&self, (path, at): (PathBuf, Position)) -> SearchInFilesEvent {
        SearchInFilesEvent::Open {
            path: self.location.root.join(path),
            at,
        }
    }

    fn dismissed(&self) -> SearchInFilesEvent {
        SearchInFilesEvent::Dismiss
    }
}

/// The search in files' keyboard is its query field.
impl Focusable for SearchInFilesView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for SearchInFilesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let character = f32::from(look::character_width(window, cx));
        let rows = self
            .search
            .rows()
            .enumerate()
            .map(|(position, shown)| match shown {
                Row::Heading {
                    name,
                    folder,
                    count,
                    ..
                } => heading(position, name, folder, count, &theme, cx),
                Row::Hit {
                    path,
                    width,
                    hit,
                    selected,
                    ..
                } => row(("search-in-files-row", position), selected, &theme, cx)
                    .debug_selector(move || format!("search-in-files-row-{position}"))
                    .justify_start()
                    .map(|row| chosen_on_click(row, (path.to_path_buf(), hit.position()), cx))
                    .child(
                        // The numbers line up at their right end, as the line numbers of a
                        // text preview do.
                        div()
                            .flex_none()
                            .flex()
                            .justify_end()
                            .w(px(character * width as f32))
                            .text_color(look::hsla(theme.dim))
                            .child(SharedString::from(hit.number())),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(look::hsla(theme.dim))
                            .child(line_text(hit, &theme)),
                    ),
            })
            .collect();
        let count = self.search.count(self.reading).map(SharedString::from);
        let notes = self
            .search
            .notes(self.reading)
            .map(SharedString::new_static);
        frame(&self.query, count, rows, notes, &theme, cx)
            .map(|search| with_list_keys(search, cx))
            .map(|search| with_wheel(search, cx))
    }
}

/// The heading of a file's matches: its name, its folder in dim text, and its count of matches
/// at the right end. It can't be selected.
fn heading(
    position: usize,
    name: &Arc<str>,
    folder: &Arc<str>,
    count: &str,
    theme: &Theme,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let dim = look::hsla(theme.dim);
    unselectable_row(("search-in-files-heading", position), cx)
        .child(
            div()
                .flex()
                .min_w_0()
                .gap(px(NAME_FOLDER_GAP))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(name)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(dim)
                        .child(SharedString::from(folder)),
                ),
        )
        .child(
            div()
                .flex_none()
                .text_color(dim)
                .child(SharedString::from(count)),
        )
}

/// The line's text in dim text with each match in the text color and medium weight, as Jan
/// picked in the prototype (`docs/design.md`, Search in files).
fn line_text(hit: &Hit, theme: &Theme) -> StyledText {
    let shown = HighlightStyle {
        color: Some(look::hsla(theme.foreground)),
        font_weight: Some(FontWeight::MEDIUM),
        ..HighlightStyle::default()
    };
    StyledText::new(SharedString::from(hit.text()))
        .with_highlights(hit.matches().iter().map(|found| (found.clone(), shown)))
}
