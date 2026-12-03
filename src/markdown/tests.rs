//! Tests of the keys that scroll Rendered Markdown and of the look of its headings.

use super::*;
use crate::keys::Modifiers;

fn press(key: &str, modifiers: Modifiers) -> Option<Scroll> {
    scroll(&KeyPress {
        key,
        modifiers,
        character: None,
    })
}

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
};

const CMD: Modifiers = Modifiers {
    platform: true,
    ..NONE
};

#[test]
fn the_arrows_scroll_one_line() {
    assert_eq!(press("up", NONE), Some(Scroll::LineUp));
    assert_eq!(press("down", NONE), Some(Scroll::LineDown));
}

#[test]
fn page_up_page_down_and_space_scroll_one_page() {
    assert_eq!(press("pageup", NONE), Some(Scroll::PageUp));
    assert_eq!(press("pagedown", NONE), Some(Scroll::PageDown));
    assert_eq!(press("space", NONE), Some(Scroll::PageDown));
}

#[test]
fn home_end_and_cmd_up_and_down_scroll_to_the_top_or_the_bottom() {
    assert_eq!(press("home", NONE), Some(Scroll::Top));
    assert_eq!(press("end", NONE), Some(Scroll::Bottom));
    assert_eq!(press("up", CMD), Some(Scroll::Top));
    assert_eq!(press("down", CMD), Some(Scroll::Bottom));
}

#[test]
fn other_keys_and_other_chords_do_not_scroll() {
    let shift = Modifiers {
        shift: true,
        ..NONE
    };
    let alt = Modifiers { alt: true, ..NONE };
    assert_eq!(press("a", NONE), None);
    assert_eq!(press("enter", NONE), None);
    assert_eq!(press("down", shift), None);
    assert_eq!(press("up", alt), None);
    assert_eq!(press("space", CMD), None);
}

#[test]
fn the_headings_of_levels_1_to_3_are_large_and_the_others_are_not() {
    assert_eq!(
        (1..=6).map(heading).collect::<Vec<_>>(),
        [
            Heading::Large(LargeHeading::First),
            Heading::Large(LargeHeading::Second),
            Heading::Large(LargeHeading::Third),
            Heading::Lower,
            Heading::Lower,
            Heading::Lower,
        ]
    );
}
