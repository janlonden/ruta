//! Tests of the sidebar's width between its two limits.

use super::*;

/// SF Mono at 12 pixels, with buttons that take 218 pixels at the toolbar's left end, in a
/// window of 1100 pixels.
const ROOM: Room = Room {
    character: 7.4,
    default: 260.,
    buttons: 218.,
    window: 1100.,
};

#[test]
fn without_a_saved_width_the_sidebar_has_the_default() {
    assert_eq!(shown(None, ROOM), 260.);
}

#[test]
fn a_saved_width_is_that_many_characters() {
    assert_eq!(shown(Some(40), ROOM), 296.);
    let larger = Room {
        character: 14.8,
        ..ROOM
    };
    assert_eq!(shown(Some(30), larger), 444.);
}

#[test]
fn the_sidebar_is_never_narrower_than_the_buttons_or_20_characters() {
    assert_eq!(shown(Some(10), ROOM), 218.);
    let few_buttons = Room {
        buttons: 100.,
        ..ROOM
    };
    assert_eq!(shown(Some(10), few_buttons), 148.);
}

#[test]
fn a_window_too_narrow_for_the_width_shows_half_its_own_width() {
    let narrow = Room {
        window: 500.,
        ..ROOM
    };
    assert_eq!(shown(Some(60), narrow), 250.);
    assert_eq!(
        shown(
            None,
            Room {
                window: 400.,
                ..ROOM
            }
        ),
        200.
    );
}

#[test]
fn a_drag_sets_the_nearest_whole_number_of_characters() {
    assert_eq!(dragged(300., ROOM), 41);
    assert_eq!(dragged(307.4, ROOM), 42);
}

#[test]
fn a_drag_stops_at_the_buttons_and_at_half_the_window() {
    // 218 pixels need 29.5 characters.
    assert_eq!(dragged(0., ROOM), 30);
    // Half the window holds 74.3 characters.
    assert_eq!(dragged(1000., ROOM), 74);
    let few_buttons = Room {
        buttons: 100.,
        ..ROOM
    };
    assert_eq!(dragged(50., few_buttons), 20);
}

#[test]
fn a_window_narrower_than_twice_the_least_width_takes_half_of_it() {
    let narrow = Room {
        window: 400.,
        ..ROOM
    };
    assert_eq!(dragged(300., narrow), 27);
    assert_eq!(dragged(50., narrow), 27);
}

#[test]
fn the_changes_segment_keeps_its_whole_width_while_files_leaves_room_for_it() {
    assert_eq!(changes_segment_least(132., 44., 79.), 79.);
    assert_eq!(changes_segment_least(132., 44., 88.), 88.);
}

#[test]
fn the_changes_segment_gives_way_to_files_when_the_switch_is_narrower_than_both() {
    assert_eq!(changes_segment_least(132., 44., 95.), 88.);
    assert_eq!(changes_segment_least(40., 44., 95.), 0.);
}
