//! Tests of the links in a terminal's line: URLs in the text, their trailing punctuation, and
//! OSC 8 hyperlinks.

use super::*;

mod hover;
mod paths;

/// The characters of `text`, without hyperlinks.
fn line(text: &str) -> Vec<Character> {
    text.chars()
        .map(|symbol| Character {
            symbol,
            hyperlink: None,
        })
        .collect()
}

/// The folder of the terminal in the tests, which a relative path resolves against.
const FOLDER: &str = "/work/ruta";

/// The home folder in the tests, which a path that starts with `~/` resolves against.
const HOME: &str = "/home/jan";

/// The link at the character `index` of `line`, in a terminal on macOS whose folder is
/// `FOLDER`.
fn link_at(line: &[Character], index: usize) -> Option<Link> {
    link_on(Platform::MacOs, line, index)
}

/// The links that may cover the character `index` of `line`, in a terminal on `platform` whose
/// folder is `FOLDER`.
fn candidates_on(platform: Platform, line: &[Character], index: usize) -> Option<Candidates> {
    let places = Places {
        folder: Some(Path::new(FOLDER)),
        home: Path::new(HOME),
        platform,
    };
    at(line, index, &places)
}

/// The first link that may cover the character `index` of `line`, in a terminal on `platform`
/// whose folder is `FOLDER`: the link itself for a URL, and the first path that the check tries.
fn link_on(platform: Platform, line: &[Character], index: usize) -> Option<Link> {
    candidates_on(platform, line, index).and_then(|candidates| candidates.links.into_iter().next())
}

/// The URL at the character `index` of `text`.
fn url_at(text: &str, index: usize) -> Option<String> {
    link_at(&line(text), index).and_then(|link| match link.target {
        Target::Url(url) => Some(url),
        Target::File { .. } => None,
    })
}

#[test]
fn a_url_in_the_text_is_found_from_any_of_its_characters() {
    let text = "see https://example.com/a?b=1 now";
    for index in 4..29 {
        assert_eq!(
            url_at(text, index).as_deref(),
            Some("https://example.com/a?b=1"),
            "{index}"
        );
    }
    assert_eq!(url_at(text, 3), None);
    assert_eq!(url_at(text, 29), None);
}

#[test]
fn punctuation_that_ends_a_sentence_is_left_out_of_a_url() {
    for (text, url) in [
        ("Go to https://example.com.", "https://example.com"),
        ("https://example.com/a, then", "https://example.com/a"),
        ("is it https://example.com/?", "https://example.com/"),
        ("wow https://example.com!", "https://example.com"),
        ("at https://example.com/a:", "https://example.com/a"),
        ("'https://example.com/a';", "https://example.com/a"),
        ("ends https://example.com/a...", "https://example.com/a"),
        ("“https://example.com/a”", "https://example.com/a"),
        ("‘https://example.com/a’", "https://example.com/a"),
    ] {
        // The index counts characters, and a curly quote takes more than one byte.
        let index = text.chars().position(|symbol| symbol == 'h').unwrap() + 9;
        assert_eq!(url_at(text, index).as_deref(), Some(url), "{text}");
    }
}

#[test]
fn a_closing_bracket_without_an_opening_one_is_left_out_of_a_url() {
    for (text, url) in [
        ("(see https://example.com/a)", "https://example.com/a"),
        (
            "(https://en.wikipedia.org/wiki/Rust_(language))",
            "https://en.wikipedia.org/wiki/Rust_(language)",
        ),
        ("[https://example.com/a].", "https://example.com/a"),
        ("https://example.com/a[1]", "https://example.com/a[1]"),
        ("(https://example.com/a).", "https://example.com/a"),
    ] {
        let index = text.find("https").unwrap() + 9;
        assert_eq!(url_at(text, index).as_deref(), Some(url), "{text}");
    }
}

#[test]
fn a_scheme_with_nothing_after_it_is_no_url() {
    assert_eq!(url_at("https:// and", 2), None);
    assert_eq!(url_at("https://.", 2), None);
}

#[test]
fn the_scheme_is_found_in_any_case() {
    assert_eq!(
        url_at("HTTP://Example.com", 0).as_deref(),
        Some("HTTP://Example.com")
    );
}

#[test]
fn a_url_that_wraps_onto_the_next_line_of_the_screen_is_one_url() {
    // Two lines of the screen, 20 columns wide, where the first wraps into the second.
    let text = "$ open https://example.com/wrapped ";
    let link = link_at(&line(text), 25).unwrap();
    assert_eq!(link.characters, 7..34);
    assert_eq!(
        link.target,
        Target::Url("https://example.com/wrapped".into())
    );
    assert_eq!(link_at(&line(text), 10), Some(link));
}

/// The characters of `text`, printed with the OSC 8 hyperlink `id` to `uri`.
fn hyperlinked(id: &str, text: &str, uri: &str) -> Vec<Character> {
    let hyperlink = Hyperlink::new(Some(id), uri.to_string());
    text.chars()
        .map(|symbol| Character {
            symbol,
            hyperlink: Some(hyperlink.clone()),
        })
        .collect()
}

#[test]
fn an_osc_8_hyperlink_covers_the_characters_printed_with_it() {
    let line = [
        line("see "),
        hyperlinked("1", "the docs", "mailto:jan@example.com"),
        line("."),
    ]
    .concat();
    for index in 4..12 {
        assert_eq!(
            link_at(&line, index),
            Some(Link {
                target: Target::Url("mailto:jan@example.com".into()),
                characters: 4..12,
            }),
            "{index}"
        );
    }
    assert_eq!(link_at(&line, 3), None);
    assert_eq!(link_at(&line, 12), None);
}

#[test]
fn an_osc_8_hyperlink_wins_over_a_url_in_its_text() {
    let line = hyperlinked("1", "https://example.com/shown", "https://example.com/real");
    assert_eq!(
        link_at(&line, 3).map(|link| link.target),
        Some(Target::Url("https://example.com/real".into()))
    );
}

#[test]
fn two_hyperlinks_side_by_side_are_two_links() {
    let line = [
        hyperlinked("1", "one", "https://example.com/1"),
        hyperlinked("2", "two", "https://example.com/2"),
    ]
    .concat();
    assert_eq!(link_at(&line, 2).map(|link| link.characters), Some(0..3));
    assert_eq!(link_at(&line, 3).map(|link| link.characters), Some(3..6));
}

#[test]
fn the_link_modifier_is_cmd_on_macos_and_ctrl_on_linux_held_alone() {
    let cmd = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    let cmd_shift = Modifiers { shift: true, ..cmd };
    assert!(is_link_modifier(cmd, Platform::MacOs));
    assert!(!is_link_modifier(ctrl, Platform::MacOs));
    assert!(!is_link_modifier(cmd_shift, Platform::MacOs));
    assert!(is_link_modifier(ctrl, Platform::Linux));
    assert!(!is_link_modifier(cmd, Platform::Linux));
    assert!(!is_link_modifier(Modifiers::default(), Platform::Linux));
    assert!(is_link_modifier(ctrl, Platform::Windows));
    assert!(!is_link_modifier(cmd, Platform::Windows));
}
