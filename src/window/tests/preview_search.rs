//! The Search row of a text preview: the find key opens it under the title row, typing counts
//! the matches as a terminal's Search row does, Enter goes to the next match, and the query
//! ignores case unless it has a capital letter.

use gpui::TestAppContext;

use super::sidebar::open_text_preview;
use super::*;

/// Opens the Search row of the text preview with the preview's find key. Kit binds the key, so
/// it isn't one of Ruta's commands that `test_keys` knows.
fn find_in_preview(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&label("cmd-f", "ctrl-f"));
    cx.run_until_parked();
}

/// Types `query` into the field that has the keyboard.
fn type_query(query: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(query);
    cx.run_until_parked();
}

/// The note that the preview's Search row draws, such as "1 of 3", or `None` when the row
/// draws none.
fn shown_note(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    cx.run_until_parked();
    cx.debug_bounds("search-row-note")?;
    window
        .read_with(cx, |this, cx| {
            this.preview().and_then(|view| view.read(cx).search_note())
        })
        .unwrap()
}

/// The space between the right end of the Search row's note and the left end of its "close".
fn note_to_close(cx: &mut VisualTestContext) -> Pixels {
    let note = bounds("search-row-note", cx);
    let close = bounds("search-row-close", cx);
    close.left() - note.right()
}

#[gpui::test]
fn a_search_in_the_preview_counts_its_matches_and_enter_goes_to_the_next(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "preview-search-count",
        &[("a.txt", "one\ntwo\none\nthree\none\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    find_in_preview(&mut cx);
    assert_eq!(shown_note(&window, &mut cx), None);

    type_query("one", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("1 of 3"));
    press("enter", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("2 of 3"));
    press("shift-enter", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("1 of 3"));

    find_in_preview(&mut cx);
    type_query("four", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("No match"));
}

#[gpui::test]
fn a_query_in_the_preview_matches_case_only_when_it_has_a_capital_letter(cx: &mut TestAppContext) {
    let repo = testing::repo("preview-search-case", &[("a.txt", "Ruta\nruta\nRUTA\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    find_in_preview(&mut cx);

    type_query("ruta", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("1 of 3"));
    // The find key on an open row selects its query, so typing replaces it.
    find_in_preview(&mut cx);
    type_query("Ruta", &mut cx);
    assert_eq!(shown_note(&window, &mut cx).as_deref(), Some("1 of 1"));
}

#[gpui::test]
fn the_note_ends_as_far_from_close_in_the_preview_as_in_a_terminal(cx: &mut TestAppContext) {
    let repo = testing::repo("preview-search-gap", &[("a.txt", "one\ntwo\none\n")]);
    let (window, mut cx) = open(&repo, cx);
    press("cmd-f", &mut cx);
    type_query("one", &mut cx);
    let in_terminal = note_to_close(&mut cx);
    press("escape", &mut cx);

    open_text_preview(&window, &["a.txt"], &mut cx);
    find_in_preview(&mut cx);
    type_query("one", &mut cx);
    assert_eq!(note_to_close(&mut cx), in_terminal);
}

#[gpui::test]
fn enter_and_shift_enter_in_the_preview_stop_at_the_last_and_the_first_match(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo(
        "preview-search-ends",
        &[("a.txt", "one\ntwo\none\nthree\none\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    find_in_preview(&mut cx);
    type_query("one", &mut cx);
    let mut notes = Vec::new();
    for key in [
        "shift-enter",
        "enter",
        "enter",
        "enter",
        "shift-enter",
        "shift-enter",
        "shift-enter",
    ] {
        press(key, &mut cx);
        notes.push(shown_note(&window, &mut cx).unwrap());
    }
    assert_eq!(
        notes,
        [
            "1 of 3", "2 of 3", "3 of 3", "3 of 3", "2 of 3", "1 of 3", "1 of 3"
        ]
    );
}

/// Reads the preview of `window` with `read`.
fn read_preview<T>(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&PreviewView, &App) -> Option<T>,
) -> Option<T> {
    window
        .read_with(cx, |this, cx| {
            this.preview().and_then(|view| read(view.read(cx), cx))
        })
        .unwrap()
}

/// A terminal's find key ignores a selection, as the test
/// `cmd_f_with_a_selection_opens_the_row_with_an_empty_query` of `search.rs` shows, so the
/// preview's does too.
#[gpui::test]
fn the_find_key_with_a_selection_opens_the_row_with_an_empty_query_as_in_a_terminal(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("preview-search-selection", &[("a.txt", "one\ntwo\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.simulate_keystrokes(&label("cmd-a", "ctrl-a"));
    cx.run_until_parked();
    assert_eq!(
        read_preview(&window, &mut cx, PreviewView::selected_text).as_deref(),
        Some("one\ntwo\n")
    );

    find_in_preview(&mut cx);
    assert_eq!(
        read_preview(&window, &mut cx, PreviewView::search_query).as_deref(),
        Some("")
    );
}

#[gpui::test]
fn the_search_rows_close_ends_12_from_the_sheets_edge_where_the_close_icon_above_it_ends(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("preview-search-close-end", &[("a.txt", "one\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    find_in_preview(&mut cx);
    // At a change of 24, font size 36, a control is more than 24 higher than its icon.
    for change in [0, 4, 24] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        let sheet = bounds("preview-sheet", &mut cx);
        let row_close = bounds("search-row-close", &mut cx);
        assert_eq!(
            f32::from(sheet.right() - row_close.right()),
            12.,
            "at a change of {change}"
        );
        // The close button has no fill, and its icon lies in its middle.
        let close = bounds("preview-Close", &mut cx);
        let icon = cx.update(|_, cx| look::parts::icon_size(cx));
        let icon_end = close.right() - (close.size.width - px(icon)) / 2.;
        assert_eq!(icon_end, row_close.right(), "at a change of {change}");
    }
}
