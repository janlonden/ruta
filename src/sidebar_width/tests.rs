//! Tests of the sidebar's width between its two limits.

use super::*;

/// SF Mono at 12 pixels, whose labels end 218 pixels from the left on macOS, in a window of
/// 1100 pixels.
const ROOM: Room = Room {
    character: 7.4,
    default: 260.,
    labels: 218.,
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
fn the_sidebar_is_never_narrower_than_its_labels_or_20_characters() {
    assert_eq!(shown(Some(10), ROOM), 218.);
    let short_labels = Room {
        labels: 100.,
        ..ROOM
    };
    assert_eq!(shown(Some(10), short_labels), 148.);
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
fn a_drag_stops_at_the_labels_and_at_half_the_window() {
    // 218 pixels need 29.5 characters.
    assert_eq!(dragged(0., ROOM), 30);
    // Half the window holds 74.3 characters.
    assert_eq!(dragged(1000., ROOM), 74);
    let short_labels = Room {
        labels: 100.,
        ..ROOM
    };
    assert_eq!(dragged(50., short_labels), 20);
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
