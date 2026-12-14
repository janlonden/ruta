//! The search row at the bottom of a terminal, from `docs/design.md`, section "Find in the
//! scrollback": what its query finds in the scrollback and the screen. This module is in the
//! shell. `crate::search_row` holds and draws the row, and `crate::search` finds the matches
//! and decides which one is current.

use std::time::Duration;

use alacritty_terminal::grid::Scroll;
use gpui::{App, Context, Div, FocusHandle, Task, Window};
use gpui_kit::component::input::Enter;

use super::TerminalView;
use crate::actions::Find;
use crate::search::Search;
use crate::search_row::SearchRow;

/// What the search row's field shows while it is empty.
const PLACEHOLDER: &str = "Find in the scrollback";

/// How long the search waits after it found the query again after output, so that a burst of
/// output costs one search per pause (`docs/design.md`, "Find in the scrollback").
pub(crate) const OUTPUT_PAUSE: Duration = Duration::from_millis(200);

/// The search row while it is open, and what its query found.
pub(super) struct ScrollbackSearch {
    row: SearchRow,
    search: Search,
    /// The pause after a search that output started, while it runs.
    pause: Option<Pause>,
}

/// The pause after a search that output started. Output during the pause waits for its end.
struct Pause {
    /// Whether output arrived during the pause, so the search runs again when it ends.
    has_output: bool,
    _timer: Task<()>,
}

impl ScrollbackSearch {
    /// Replaces the search and the note about it.
    fn set_search(&mut self, search: Search) {
        self.row.set_note(search.note());
        self.search = search;
    }
}

impl TerminalView {
    /// Opens the search row with the keyboard in its field. On an open row it selects the
    /// query, so typing replaces it.
    pub(super) fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.search_row {
            open.row.select_query(window, cx);
            return;
        }
        self.search_row = Some(ScrollbackSearch {
            row: SearchRow::open(PLACEHOLDER, Self::search_for, window, cx),
            search: Search::default(),
            pause: None,
        });
        cx.notify();
    }

    /// Finds `query` and scrolls to its newest match. A query with no match leaves the scroll
    /// where it was.
    fn search_for(&mut self, query: &str, cx: &mut Context<Self>) {
        let Some(open) = &mut self.search_row else {
            return;
        };
        open.set_search(Search::find(&self.pty.term().lock(), query));
        self.show_current_match();
        cx.notify();
    }

    /// Finds the query again after new output: at once when no pause runs, and otherwise when
    /// the pause ends. The search holds the terminal's lock, which the paint and the reader of
    /// the shell's output need too, so it runs on the main thread and at most once per pause.
    pub(super) fn find_after_output(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &mut self.search_row else {
            return;
        };
        if let Some(pause) = &mut open.pause {
            pause.has_output = true;
            return;
        }
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(OUTPUT_PAUSE).await;
                // The update fails only once the terminal is gone, and then no search is left.
                let pauses_again = this.update(cx, Self::end_pause).unwrap_or(false);
                if !pauses_again {
                    break;
                }
            }
        });
        open.pause = Some(Pause {
            has_output: false,
            _timer: timer,
        });
        self.find_again();
    }

    /// Ends the pause after a search, or finds the query again when output arrived during it
    /// and starts another pause. Returns whether another pause runs.
    fn end_pause(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(open) = &mut self.search_row else {
            return false;
        };
        let Some(pause) = &mut open.pause else {
            return false;
        };
        if !pause.has_output {
            open.pause = None;
            return false;
        }
        pause.has_output = false;
        self.find_again();
        cx.notify();
        true
    }

    /// Finds the query again after the text changed, with the current match on the same text.
    /// It doesn't scroll, so the terminal stays where the user left it.
    pub(super) fn find_again(&mut self) {
        let Some(open) = &mut self.search_row else {
            return;
        };
        let search = std::mem::take(&mut open.search);
        open.set_search(search.after_output(&self.pty.term().lock()));
    }

    /// Goes to the older match on Enter and to the newer one on Shift+Enter.
    fn step(&mut self, enter: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.search_row else {
            return;
        };
        let search = std::mem::take(&mut open.search);
        open.set_search(if enter.shift {
            search.newer()
        } else {
            search.older()
        });
        self.show_current_match();
        cx.notify();
    }

    /// Scrolls the terminal so the current match shows, its start at least when it is taller
    /// than the screen.
    fn show_current_match(&self) {
        let Some(search) = self.search() else {
            return;
        };
        let mut term = self.pty.term().lock();
        let Some(found) = search.current(&term) else {
            return;
        };
        term.scroll_to_point(*found.end());
        term.scroll_to_point(*found.start());
    }

    /// Closes the search row, which clears the highlight, scrolls to the bottom and gives the
    /// keyboard back to the terminal.
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_row = None;
        self.pty.term().lock().scroll_display(Scroll::Bottom);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// What the open search row found, or `None` while the row is closed.
    pub(crate) fn search(&self) -> Option<&Search> {
        self.search_row.as_ref().map(|open| &open.search)
    }

    /// Where the keyboard goes when the window gives it to this terminal: the field of the
    /// open search row, or the terminal's text.
    pub(crate) fn keyboard_handle(&self, cx: &App) -> FocusHandle {
        self.search_row.as_ref().map_or_else(
            || self.focus_handle.clone(),
            |open| open.row.field_handle(cx),
        )
    }

    /// The text in the field of the open search row.
    #[cfg(all(test, unix))]
    pub(crate) fn search_query(&self, cx: &App) -> Option<String> {
        Some(self.search_row.as_ref()?.row.query(cx))
    }

    /// The note that the open search row draws, such as "3 of 17".
    #[cfg(all(test, unix))]
    pub(crate) fn search_note(&self) -> Option<String> {
        self.search_row.as_ref()?.row.note()
    }

    /// Whether the field of the open search row has the keyboard.
    #[cfg(all(test, unix))]
    pub(crate) fn search_field_has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.search_row
            .as_ref()
            .is_some_and(|open| open.row.field_handle(cx).is_focused(window))
    }

    /// The search row under the terminal's text, while it is open.
    pub(super) fn render_search_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.search_row.as_ref()?;
        Some(open.row.render(Self::step, Self::close_search, window, cx))
    }
}
