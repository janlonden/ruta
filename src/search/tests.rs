use alacritty_terminal::event::VoidListener;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::*;

/// A terminal of `columns` by `lines` that has printed `text`.
fn term(columns: usize, lines: usize, text: &str) -> Term<VoidListener> {
    let mut term = Term::new(
        Config::default(),
        &TermSize::new(columns, lines),
        VoidListener,
    );
    print(&mut term, text);
    term
}

/// Prints `text` into `term`, as output from its program.
fn print(term: &mut Term<VoidListener>, text: &str) {
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    processor.advance(term, text.as_bytes());
}

/// The lines "line 1" to "line `count`", each with its line break.
fn numbered_lines(count: usize) -> String {
    (1..=count)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n"
}

/// The line and column in `term` where the current match starts.
fn current_start(search: &Search, term: &Term<VoidListener>) -> Option<(i32, usize)> {
    search
        .current(term)
        .map(|found| (found.start().line.0, found.start().column.0))
}

#[test]
fn a_query_goes_to_the_match_nearest_the_bottom() {
    let term = term(20, 5, "apple\r\npear\r\napple pie\r\nplum");
    let search = Search::find(&term, "apple");
    assert_eq!(current_start(&search, &term), Some((2, 0)));
}

#[test]
fn a_query_is_plain_text_and_not_a_regex() {
    let term = term(20, 5, "a.c (x)\r\nabc x\r\n");
    assert_eq!(
        current_start(&Search::find(&term, "a.c (x)"), &term),
        Some((0, 0))
    );
    assert_eq!(
        current_start(&Search::find(&term, "a.c (x"), &term),
        Some((0, 0))
    );
    assert_eq!(current_start(&Search::find(&term, "[a]"), &term), None);
}

#[test]
fn a_lowercase_query_matches_any_case() {
    let term = term(20, 5, "Ruta\r\nruta\r\nRUTA\r\n");
    assert_eq!(Search::find(&term, "ruta").count(), 3);
}

#[test]
fn a_query_with_a_capital_letter_matches_case_exactly() {
    let term = term(20, 5, "Ruta\r\nruta\r\nRUTA\r\n");
    let search = Search::find(&term, "Ruta");
    assert_eq!(search.count(), 1);
    assert_eq!(current_start(&search, &term), Some((0, 0)));
}

#[test]
fn enter_goes_to_older_matches_and_stops_at_the_oldest() {
    let term = term(20, 5, "ab\r\nab\r\nab\r\n");
    let search = Search::find(&term, "ab").older();
    assert_eq!(current_start(&search, &term), Some((1, 0)));
    let search = search.older().older();
    assert_eq!(current_start(&search, &term), Some((0, 0)));
}

#[test]
fn shift_enter_goes_to_newer_matches_and_stops_at_the_newest() {
    let term = term(20, 5, "ab\r\nab\r\nab\r\n");
    let search = Search::find(&term, "ab").older().older().newer();
    assert_eq!(current_start(&search, &term), Some((1, 0)));
    let search = search.newer().newer();
    assert_eq!(current_start(&search, &term), Some((2, 0)));
}

#[test]
fn only_the_last_and_the_first_match_are_at_an_end() {
    assert!(is_at_end(2, 3, false));
    assert!(!is_at_end(1, 3, false));
    assert!(is_at_end(0, 3, true));
    assert!(!is_at_end(1, 3, true));
    assert!(is_at_end(0, 0, false));
    assert!(is_at_end(0, 0, true));
}

#[test]
fn enter_and_shift_enter_without_a_match_change_nothing() {
    let term = term(20, 5, "ab\r\n");
    let search = Search::find(&term, "xy");
    assert_eq!(search.clone().older(), search);
    assert_eq!(search.clone().newer(), search);
}

#[test]
fn the_search_covers_the_scrollback_above_the_screen() {
    let term = term(20, 5, &numbered_lines(20));
    let search = Search::find(&term, "line 3");
    // The screen shows lines 17 to 20, so line 3 is 14 lines above its top.
    assert_eq!(current_start(&search, &term), Some((-14, 0)));
}

#[test]
fn a_match_may_wrap_onto_the_next_line() {
    let term = term(5, 5, "xxxabcdef\r\n");
    let found = Search::find(&term, "abcd").current(&term).unwrap();
    assert_eq!(*found.start(), Point::new(Line(0), Column(3)));
    assert_eq!(*found.end(), Point::new(Line(1), Column(1)));
}

#[test]
fn on_the_alternate_screen_the_search_covers_the_screen_only() {
    let text = numbered_lines(20) + "\x1b[?1049hline on the alternate screen";
    let term = term(20, 5, &text);
    let search = Search::find(&term, "line");
    assert_eq!(search.count(), 1);
}

#[test]
fn a_query_without_a_match_says_so_and_an_empty_query_says_nothing() {
    let term = term(20, 5, "ab\r\n");
    assert_eq!(
        Search::find(&term, "xy").note().as_deref(),
        Some("No match")
    );
    assert_eq!(Search::find(&term, "").note(), None);
}

#[test]
fn the_note_counts_the_current_match_from_the_newest() {
    let term = term(20, 5, "ab\r\nab\r\nab\r\n");
    let search = Search::find(&term, "ab");
    assert_eq!(search.note().as_deref(), Some("1 of 3"));
    let search = search.older();
    assert_eq!(search.note().as_deref(), Some("2 of 3"));
    assert_eq!(search.older().older().note().as_deref(), Some("3 of 3"));
}

#[test]
fn new_output_counts_new_matches_and_keeps_the_current_match_on_the_same_text() {
    let mut term = term(20, 5, "1 ab\r\n2 ab\r\n");
    let search = Search::find(&term, "ab").older();
    assert_eq!(current_start(&search, &term), Some((0, 2)));
    // Four lines from the third line down scroll the screen up by two lines.
    print(&mut term, "x\r\n3 ab\r\ny\r\nz\r\n");
    let search = search.after_output(&term);
    assert_eq!(current_start(&search, &term), Some((-2, 2)));
    assert_eq!(search.note().as_deref(), Some("3 of 3"));
}

#[test]
fn output_that_brings_the_first_match_makes_it_current() {
    let mut term = term(20, 5, "x\r\n");
    let search = Search::find(&term, "ab");
    print(&mut term, "1 ab\r\n2 ab\r\n");
    let search = search.after_output(&term);
    assert_eq!(current_start(&search, &term), Some((2, 2)));
}

/// What `search` marks on `lines` of `term`, walked from the first line in reading order: "c"
/// for the current match, "o" for another match and "." for no match.
fn marks(
    search: &Search,
    term: &Term<VoidListener>,
    lines: std::ops::RangeInclusive<i32>,
) -> Vec<String> {
    let columns = term.columns();
    let mut marks = search.marks(term, Point::new(Line(*lines.start()), Column(0)));
    lines
        .map(|line| {
            (0..columns)
                .map(
                    |column| match marks.at(Point::new(Line(line), Column(column))) {
                        Some(InMatch::Current) => 'c',
                        Some(InMatch::Other) => 'o',
                        None => '.',
                    },
                )
                .collect()
        })
        .collect()
}

#[test]
fn the_marks_tell_the_current_match_from_the_others() {
    let term = term(8, 5, "ab x ab\r\nab\r\n");
    let search = Search::find(&term, "ab").older();
    assert_eq!(marks(&search, &term, 0..=1), ["oo...cc.", "oo......"]);
}

#[test]
fn the_marks_start_at_the_top_line_shown_and_cover_a_match_that_starts_above_it() {
    let term = term(5, 5, "abcd\r\nxxxabcdef\r\n");
    let search = Search::find(&term, "abcd");
    assert_eq!(marks(&search, &term, 1..=2), ["...cc", "cc..."]);
}

#[test]
fn the_current_match_stays_on_its_text_when_output_scrolls_before_the_next_search() {
    let mut term = term(20, 5, "apple\r\n");
    let search = Search::find(&term, "apple");
    assert_eq!(current_start(&search, &term), Some((0, 0)));
    // Five lines below the first line scroll the screen up by two lines.
    print(&mut term, "a\r\nb\r\nc\r\nd\r\ne\r\n");
    assert_eq!(current_start(&search, &term), Some((-2, 0)));
}

#[test]
fn the_marks_stay_on_their_text_when_output_scrolls_before_the_next_search() {
    let mut term = term(8, 5, "ab x ab\r\nab\r\n");
    let search = Search::find(&term, "ab").older();
    // Four lines below the second line, each with its line break, scroll the screen up by two
    // lines.
    print(&mut term, "a\r\nb\r\nc\r\nd\r\n");
    assert_eq!(marks(&search, &term, -2..=-1), ["oo...cc.", "oo......"]);
}
