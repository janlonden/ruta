//! The scopes Files and In files of the command palette in the shell: the reading of the files
//! and the search in files off the main thread, and the rows of files and matching lines, from
//! `docs/design.md`, sections "Find a file" and "Search in files".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    AnyElement, App, Context, Div, HighlightStyle, SharedString, Stateful, StyledText, Task,
    Window, div, prelude::*, px,
};

use super::{PaletteView, palette_row};
use crate::cancel::{self, Cancel, Token};
use crate::colors::Theme;
use crate::file_search::{self, Files, LIMIT};
use crate::git::Location;
use crate::list::{Scroll, shown_rows};
use crate::list_view::{chosen_on_click, folder_cell, name_and_folder, name_cell, with_fill};
use crate::look::parts::icon;
use crate::look::{self, FILE_NAME_WEIGHT, Icon, MATCH_WEIGHT};
use crate::palette::{Choice, Palette};
use crate::search_in_files::{self, Hit, PlainQuery, Row};

/// Where Files and In files search, and the reading of the files and the search in files that
/// run for the palette. Dropping a task or a `Cancel` stops what it runs, so closing the
/// palette stops both.
pub(super) struct Searches {
    /// The file tree's root and kind, or `None` while the sidebar has no folder.
    location: Option<Location>,
    show_ignored: bool,
    reading: Running,
    /// The search for the current query. Its `Cancel` ends it also when it finds nothing and
    /// so never learns that no one reads its lines.
    finding_lines: Running,
}

/// A task that adds what a search off the main thread finds, and the `Cancel` that ends that
/// search. Dropping it stops both.
struct Running {
    _task: Task<()>,
    _cancel: Option<Cancel>,
}

impl Running {
    /// Nothing running.
    fn none() -> Running {
        Running {
            _task: Task::ready(()),
            _cancel: None,
        }
    }
}

impl Searches {
    /// No search running yet in the file tree of `location`.
    pub(super) fn new(location: Option<Location>, show_ignored: bool) -> Searches {
        Searches {
            location,
            show_ignored,
            reading: Running::none(),
            finding_lines: Running::none(),
        }
    }

    /// `path`, relative to the root of the file tree, as an absolute path.
    pub(super) fn absolute(&self, path: &Path) -> PathBuf {
        self.location
            .as_ref()
            .map_or_else(|| path.to_path_buf(), |location| location.root.join(path))
    }
}

impl PaletteView {
    /// Starts what the scope needs: the reading of the files once All or Files shows, and the
    /// search in files when In files shows a query that it hasn't searched for.
    pub(super) fn follow_scope(&mut self, cx: &mut Context<Self>) {
        if self.palette.wants_files()
            && let Some(location) = self.searches.location.clone()
        {
            let (cancel, token) = cancel::new();
            self.change(Palette::reading_files);
            self.searches.reading = Running {
                _task: self.read_files(location, token, cx),
                _cancel: Some(cancel),
            };
        }
        if self.palette.searches_lines_again() {
            let (palette, query) = std::mem::take(&mut self.palette).searching_lines();
            self.palette = palette;
            let location = self.searches.location.clone();
            self.searches.finding_lines = match (query, location) {
                (Some(query), Some(location)) => {
                    let (cancel, token) = cancel::new();
                    Running {
                        _task: self.find_lines(location, query, token, cx),
                        _cancel: Some(cancel),
                    }
                }
                // Without a file tree there is nothing to search.
                (Some(_), None) => {
                    self.change(|palette| palette.lines_found(false));
                    Running::none()
                }
                (None, _) => Running::none(),
            };
        }
    }

    /// Takes `location` once the sidebar finds the folder that a palette opened before it
    /// searches, and starts what the scope needs there.
    pub(crate) fn follow_location(&mut self, location: Option<&Location>, cx: &mut Context<Self>) {
        let Some(location) = location.filter(|_| self.searches.location.is_none()) else {
            return;
        };
        self.searches.location = Some(location.clone());
        self.change(Palette::with_folder);
        self.follow_scope(cx);
        cx.notify();
    }

    /// Replaces the palette with what `change` makes of it.
    fn change(&mut self, change: impl FnOnce(Palette) -> Palette) {
        self.palette = change(std::mem::take(&mut self.palette));
    }

    /// Reads the files of `location` off the main thread and adds them as they arrive.
    fn read_files(&self, location: Location, token: Token, cx: &mut Context<Self>) -> Task<()> {
        let show_ignored = self.searches.show_ignored;
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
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
        cx.spawn(async move |this, cx| {
            while let Some(mut batch) = receiver.next().await {
                // Batches that queued up while the list was drawn go in together.
                while let Ok(more) = receiver.try_recv() {
                    batch.extend(more);
                }
                let added = this.update(cx, |this, cx| {
                    this.change(|palette| palette.with_files(batch));
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
            let limited = find.await;
            // The update fails only once the palette is closed, and then no one reads the note.
            this.update(cx, |this, cx| {
                this.change(|palette| palette.files_read(limited));
                cx.notify();
            })
            .ok();
        })
    }

    /// Searches the files of `location` for `query` off the main thread and adds the lines as
    /// they arrive.
    fn find_lines(
        &self,
        location: Location,
        query: PlainQuery,
        token: Token,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let show_ignored = self.searches.show_ignored;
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
                    this.change(|palette| palette.with_hits(batch));
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
            let limited = find.await;
            // The update fails only once the palette is closed, and then no one reads the count.
            this.update(cx, |this, cx| {
                this.change(|palette| palette.lines_found(limited));
                cx.notify();
            })
            .ok();
        })
    }
}

/// The rows of Files that show.
pub(super) fn render_files(
    palette: &Palette,
    theme: &Theme,
    cx: &Context<PaletteView>,
) -> Vec<AnyElement> {
    let search = palette.file_search();
    let selected = search.selected_index();
    shown_rows(search.matches(), search.shown())
        .map(|(index, path)| {
            render_file(index, Some(index) == selected, path, theme, cx).into_any_element()
        })
        .collect()
}

/// The row at `index` of the file at `path`, relative to the root: the file's icon, its name,
/// and its folder in dim text. Enter or a click opens it in the Preview.
pub(super) fn render_file(
    index: usize,
    selected: bool,
    path: &Path,
    theme: &Theme,
    cx: &Context<PaletteView>,
) -> Stateful<Div> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(Path::new("")).display();
    let row = palette_row(index, Some(file_icon(theme, cx)), cx).child(name_and_folder(
        name_cell(name.into_owned()).debug_selector(move || format!("file-search-name-{index}")),
        folder_cell(folder.to_string(), theme)
            .map(|folder| folder.debug_selector(move || format!("file-search-folder-{index}"))),
    ));
    chosen_on_click(
        with_fill(row, selected, theme),
        Choice::File(path.to_path_buf()),
        cx,
    )
}

/// The rows of In files that show: a heading per file and a row per matching line.
pub(super) fn render_lines(
    palette: &Palette,
    theme: &Theme,
    window: &Window,
    cx: &Context<PaletteView>,
) -> Vec<AnyElement> {
    let character = f32::from(look::character_width(window, cx));
    palette
        .search_in_files()
        .rows()
        .enumerate()
        .map(|(position, shown)| match shown {
            Row::Heading {
                name,
                folder,
                count,
                ..
            } => heading(position, name, folder, count, theme, cx).into_any_element(),
            Row::Hit {
                path,
                width,
                hit,
                selected,
                ..
            } => {
                let row = palette_row(position, None, cx)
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
                            .child(line_text(hit, theme)),
                    );
                chosen_on_click(
                    with_fill(row, selected, theme),
                    Choice::Line(path.to_path_buf(), hit.position()),
                    cx,
                )
                .into_any_element()
            }
        })
        .collect()
}

/// The icon of a file's row and of a heading of In files.
fn file_icon(theme: &Theme, cx: &App) -> AnyElement {
    icon(Icon::File, look::hsla(theme.dim), cx).into_any_element()
}

/// The heading of a file's matches: the file's icon, its name, its folder in dim text, and its
/// count of matches at the right end. It can't be selected.
fn heading(
    position: usize,
    name: &Arc<str>,
    folder: &Arc<str>,
    count: &str,
    theme: &Theme,
    cx: &App,
) -> Stateful<Div> {
    let dim = look::hsla(theme.dim);
    palette_row(position, Some(file_icon(theme, cx)), cx)
        .child(name_and_folder(
            name_cell(SharedString::from(name))
                .debug_selector(move || format!("search-in-files-name-{position}"))
                .font_weight(FILE_NAME_WEIGHT),
            folder_cell(SharedString::from(folder), theme).map(|folder| {
                folder.debug_selector(move || format!("search-in-files-folder-{position}"))
            }),
        ))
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
        font_weight: Some(MATCH_WEIGHT),
        ..HighlightStyle::default()
    };
    StyledText::new(SharedString::from(hit.text()))
        .with_highlights(hit.matches().iter().map(|found| (found.clone(), shown)))
}
