//! Tests of the query rule and the rows of a search in files.

use super::*;
use crate::file_search::Reading;
use crate::list::{List, Scroll, VISIBLE_ROWS};

fn first_match<'a>(query: &str, text: &'a str) -> Option<&'a str> {
    let query = PlainQuery::new(query).unwrap();
    query.find_in(text, 0).map(|found| &text[found])
}

#[test]
fn a_query_in_lowercase_ignores_case() {
    assert_eq!(first_match("grid", "let Grid = 1;"), Some("Grid"));
    assert_eq!(first_match("äpple", "ett ÄPPLE"), Some("ÄPPLE"));
}

#[test]
fn a_capital_letter_makes_the_query_match_case() {
    assert_eq!(first_match("Grid", "grid and GRID"), None);
    assert_eq!(first_match("Grid", "grid and Grid"), Some("Grid"));
}

#[test]
fn a_query_is_plain_text_without_regex() {
    assert_eq!(first_match("a.b", "axb"), None);
    assert_eq!(first_match("a.b", "axb a.b"), Some("a.b"));
    assert_eq!(first_match("(x", "f(x)"), Some("(x"));
}

#[test]
fn an_empty_query_searches_nothing() {
    assert_eq!(PlainQuery::new(""), None);
}

#[test]
fn a_search_from_a_byte_finds_the_next_match() {
    let query = PlainQuery::new("ab").unwrap();
    assert_eq!(query.find_in("ab ab", 1), Some(3..5));
}

/// The place of a match on `line`.
fn at(line: u32) -> Position {
    Position { line, column: None }
}

fn hit(query: &str, text: &str) -> Hit {
    Hit::new(7, text, &PlainQuery::new(query).unwrap())
}

/// The row's text with each match in brackets, and an ellipsis where the start is cut.
fn marked(hit: &Hit) -> String {
    let text = hit.text();
    let (mut shown, end) =
        hit.matches()
            .iter()
            .fold((String::new(), 0), |(mut shown, at), found| {
                shown.push_str(&text[at..found.start]);
                shown.push('[');
                shown.push_str(&text[found.clone()]);
                shown.push(']');
                (shown, found.end)
            });
    shown.push_str(&text[end..]);
    shown
}

#[test]
fn a_row_shows_the_line_from_its_indent_with_every_match_marked() {
    assert_eq!(
        marked(&hit("sel", "        let selected = self.selected();")),
        "let [sel]ected = [sel]f.[sel]ected();"
    );
}

#[test]
fn a_match_in_the_indent_marks_only_what_the_row_shows() {
    assert_eq!(marked(&hit(" ", "    x y")), "x[ ]y");
    assert_eq!(marked(&hit("  x", "    x y")), "[x] y");
    let line = format!("    {} end", "x".repeat(100));
    assert_eq!(
        marked(&hit("  x", &line)),
        format!("[x]{}", &"x".repeat(100)[..77])
    );
}

#[test]
fn a_match_past_the_room_of_a_row_cuts_the_start_of_the_line() {
    let line = format!("    {}needle end", "x".repeat(100));
    let shown = marked(&hit("needle", &line));
    // A third of the 70 characters stays before the match, less the ellipsis.
    assert_eq!(shown, format!("…{}[needle] end", "x".repeat(22)));
}

#[test]
fn a_long_line_keeps_a_few_characters_past_the_room() {
    let line = format!("needle {}", "x".repeat(500));
    assert_eq!(hit("needle", &line).text().chars().count(), 78);
}

#[test]
fn tabs_and_control_characters_show_as_spaces_and_a_carriage_return_goes() {
    assert_eq!(marked(&hit("b", "\ta\tb\u{1b}c\r")), "a [b] c");
}

/// A search for "x" that found `hits`, each a path, a line number and the line's text.
fn found(hits: &[(&str, u32, &str)]) -> Vec<(PathBuf, Hit)> {
    let query = PlainQuery::new("x").unwrap();
    hits.iter()
        .map(|&(path, line, text)| (PathBuf::from(path), Hit::new(line, text, &query)))
        .collect()
}

fn search(hits: &[(&str, u32, &str)]) -> SearchInFiles {
    SearchInFiles::default().with_hits(found(hits))
}

/// The rows that show: a heading as its path and count, and a match as its line number and
/// text, with `>` before the selected one.
fn rows(search: &SearchInFiles) -> Vec<String> {
    search
        .rows()
        .map(|row| match row {
            Row::Heading { path, count, .. } => format!("{} {count}", path.display()),
            Row::Hit {
                width,
                hit,
                selected,
                ..
            } => format!(
                "{}{:>width$} {}",
                if selected { ">" } else { " " },
                hit.number(),
                hit.text()
            ),
        })
        .collect()
}

/// A search with one file of `count` matches on lines 1, 2, 3 and on.
fn one_file(count: u32) -> SearchInFiles {
    let lines: Vec<(&str, u32, &str)> = (1..=count).map(|line| ("a.rs", line, "x")).collect();
    search(&lines)
}

#[test]
fn the_matches_show_under_a_heading_per_file_with_its_count_and_the_first_is_selected() {
    let search = search(&[
        ("src/a.rs", 3, "x = 1"),
        ("src/a.rs", 12, "y = x"),
        ("b.rs", 7, "x"),
    ]);
    assert_eq!(
        rows(&search),
        ["src/a.rs 2", ">  3 x = 1", "  12 y = x", "b.rs 1", "   7 x",]
    );
    assert_eq!(search.chosen(), Some((PathBuf::from("src/a.rs"), at(3))));
}

#[test]
fn a_batch_that_goes_on_with_the_last_file_adds_to_its_group() {
    let search =
        search(&[("a.rs", 1, "x")]).with_hits(found(&[("a.rs", 2, "x"), ("b.rs", 1, "x")]));
    assert_eq!(
        rows(&search),
        ["a.rs 2", ">  1 x", "   2 x", "b.rs 1", "   1 x"]
    );
}

#[test]
fn the_line_numbers_line_up_at_the_width_of_the_widest_that_shows() {
    let search = search(&[("a.rs", 9, "x"), ("a.rs", 12345, "x")]);
    assert_eq!(rows(&search), ["a.rs 2", ">    9 x", " 12345 x"]);
}

#[test]
fn the_arrows_move_over_the_matches_only_and_wrap_at_both_ends() {
    let search = search(&[("a.rs", 1, "x"), ("b.rs", 2, "x")]);
    let search = search.select_next();
    assert_eq!(search.chosen(), Some((PathBuf::from("b.rs"), at(2))));
    let search = search.select_next();
    assert_eq!(search.chosen(), Some((PathBuf::from("a.rs"), at(1))));
    let search = search.select_previous();
    assert_eq!(search.chosen(), Some((PathBuf::from("b.rs"), at(2))));
}

#[test]
fn the_box_shows_at_most_twelve_rows() {
    assert_eq!(rows(&one_file(20)).len(), VISIBLE_ROWS);
}

#[test]
fn the_heading_of_the_top_file_stays_in_the_first_row_while_the_rows_scroll() {
    let search = one_file(20).scrolled(5.);
    let shown = rows(&search);
    assert_eq!(shown[0], "a.rs 20");
    assert_eq!(shown[1], "   6 x");
}

#[test]
fn the_wheel_never_leaves_the_selected_match_under_the_heading() {
    // The first match is selected, on the row under the heading. A turn down would put it in
    // the top row, so the rows step past it.
    let down = one_file(20).scrolled(1.);
    assert_eq!(rows(&down)[..2], ["a.rs 20", "   3 x"]);
    // A turn back up would put it in the top row too, so it shows under the heading.
    let up = one_file(20).scrolled(2.).scrolled(-1.);
    assert_eq!(rows(&up)[..2], ["a.rs 20", ">  1 x"]);
    // Past the selection the wheel moves one row at a time.
    let further = down.scrolled(1.);
    assert_eq!(rows(&further)[..2], ["a.rs 20", "   4 x"]);
}

#[test]
fn a_selection_that_moves_past_the_last_row_scrolls_it_into_view_under_the_heading() {
    let search = (0..12).fold(one_file(20), |search, _| search.select_next());
    let shown = rows(&search);
    assert_eq!(shown[0], "a.rs 20");
    assert_eq!(shown.last().unwrap(), "> 13 x");
    let search = (0..12).fold(search, |search, _| search.select_previous());
    assert_eq!(rows(&search)[1], ">  1 x");
}

/// The dim lines under the rows.
fn notes(search: &SearchInFiles, reading: Reading) -> Vec<&'static str> {
    search.notes(reading).collect()
}

fn searching(text: &str) -> SearchInFiles {
    SearchInFiles::new(PlainQuery::new(text))
}

#[test]
fn an_empty_query_shows_the_rule_of_the_query_under_the_field() {
    let search = searching("");
    assert_eq!(
        notes(&search, Reading::Done),
        ["Plain text. A capital letter makes the search match case."]
    );
    assert_eq!(search.count(Reading::Done), None);
}

#[test]
fn the_count_beside_the_query_says_whether_the_search_still_runs() {
    let search = searching("x");
    assert_eq!(search.count(Reading::Running).as_deref(), Some("Searching"));
    let search = search.with_hits(found(&[
        ("a.rs", 1, "x"),
        ("a.rs", 2, "x"),
        ("b.rs", 1, "x"),
    ]));
    assert_eq!(
        search.count(Reading::Running).as_deref(),
        Some("Searching: 3 in 2 files")
    );
    assert_eq!(search.count(Reading::Done).as_deref(), Some("3 in 2 files"));
    assert_eq!(notes(&search, Reading::Done), Vec::<&str>::new());
}

#[test]
fn one_match_in_one_file_has_no_plural() {
    let search = searching("x").with_hits(found(&[("a.rs", 1, "x")]));
    assert_eq!(search.count(Reading::Done).as_deref(), Some("1 in 1 file"));
}

#[test]
fn a_search_that_found_nothing_says_no_match_and_whether_it_stopped_at_the_limit() {
    let search = searching("x");
    assert_eq!(search.count(Reading::Done), None);
    assert_eq!(notes(&search, Reading::Done), ["No match"]);
    assert_eq!(
        notes(&search, Reading::Limited),
        ["No match", "The search stopped at 100,000 files."]
    );
    assert_eq!(notes(&search, Reading::Running), Vec::<&str>::new());
}

/// The lines that `find` hands over for "needle" in `location`, with `token`.
fn found_by_find(location: &crate::git::Location, token: &crate::cancel::Token) -> Vec<u32> {
    let query = PlainQuery::new("needle").unwrap();
    let mut lines = Vec::new();
    find(location, false, &query, token, |(_, hit)| {
        lines.push(hit.position().line);
        true
    });
    lines
}

#[test]
fn a_cancelled_search_hands_over_no_line_in_a_repo_or_a_folder() {
    let repo = crate::testing::repo("search-in-files-cancel", &[("a.txt", "needle\n")]);
    let folder = crate::testing::folder("search-in-files-cancel-folder");
    crate::testing::write(&folder, "a.txt", "needle\n");
    for location in [crate::git::locate(&repo), crate::git::locate(&folder)] {
        let (cancel, token) = crate::cancel::new();
        assert_eq!(found_by_find(&location, &token), [1], "{location:?}");
        drop(cancel);
        assert_eq!(found_by_find(&location, &token), Vec::<u32>::new());
    }
}

#[cfg(unix)]
#[test]
fn a_line_is_handed_over_before_the_search_reads_the_next_file() {
    let folder = crate::testing::folder("search-in-files-at-once");
    crate::testing::write(&folder, "a.txt", "needle\n");
    std::fs::create_dir(folder.join("sub")).unwrap();
    let fifo = folder.join("sub/fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let (sender, receiver) = std::sync::mpsc::channel();
    let location = crate::git::locate(&folder);
    let search = std::thread::spawn(move || {
        let (_cancel, token) = crate::cancel::new();
        let query = PlainQuery::new("needle").unwrap();
        find(&location, false, &query, &token, |(_, hit)| {
            sender.send(hit.position().line).is_ok()
        });
    });
    // The search waits in its open of the FIFO until the test opens it to write.
    let first = receiver.recv_timeout(std::time::Duration::from_secs(5));
    release(&fifo, &receiver);
    search.join().unwrap();
    assert_eq!(first, Ok(1));
}

/// Opens `fifo` to write and closes it, again and again, until the search that reads it and
/// sends on `receiver` has ended. It fails the test after 10 seconds, without waiting for the
/// search. One open is not enough on macOS: a writer that closes while the reader's open still
/// sleeps can leave the reader waiting in `read` with no writer (`docs/facts.md`, macOS).
#[cfg(unix)]
fn release(fifo: &std::path::Path, receiver: &std::sync::mpsc::Receiver<u32>) {
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    let start = Instant::now();
    loop {
        // Without `O_NONBLOCK` the open would wait for a reader, which the search may never be.
        match std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(fifo)
        {
            Ok(writer) => drop(writer),
            Err(error) => assert_eq!(
                error.raw_os_error(),
                Some(libc::ENXIO),
                "the FIFO can't be opened to write: {error}"
            ),
        }
        if receiver.recv_timeout(Duration::from_millis(50)) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the search still waits on the FIFO"
        );
    }
}

#[test]
fn a_search_in_a_repo_finds_the_lines_of_a_repo_inside_it() {
    let repo = crate::testing::repo("search-in-files-nested", &[("a.txt", "needle\n")]);
    let nested = repo.join("nested");
    std::fs::create_dir(&nested).unwrap();
    crate::testing::git(&nested, &["init", "-q"]);
    crate::testing::write(&nested, "inner.txt", "x\nneedle\n");
    crate::testing::write_bytes(&nested, "binary.txt", b"needle\0\n");
    let (_cancel, token) = crate::cancel::new();
    let query = PlainQuery::new("needle").unwrap();
    let mut lines = Vec::new();
    find(
        &crate::git::locate(&repo),
        false,
        &query,
        &token,
        |(path, hit)| {
            lines.push((crate::testing::slashed(&path), hit.position().line));
            true
        },
    );
    lines.sort();
    assert_eq!(
        lines,
        [
            ("a.txt".to_string(), 1),
            ("nested/inner.txt".to_string(), 2)
        ]
    );
}

#[test]
fn a_box_with_room_for_no_row_shows_the_selected_match_without_its_heading() {
    let search = one_file(3).fitting(0);
    assert_eq!(rows(&search), [">  1 x"]);
    let search = search.select_next();
    assert_eq!(rows(&search), [">  2 x"]);
    let search = search.fitting(1);
    assert_eq!(rows(&search), ["a.rs 3", ">  2 x"]);
}

#[test]
fn a_box_with_room_for_one_row_still_shows_the_heading_and_the_selected_match() {
    let search = one_file(3).fitting(1);
    assert_eq!(rows(&search), ["a.rs 3", ">  1 x"]);
    let search = search.select_next();
    assert_eq!(rows(&search), ["a.rs 3", ">  2 x"]);
}
