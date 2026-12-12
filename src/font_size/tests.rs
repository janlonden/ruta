//! Tests of the font size, its limits and its change.

use super::*;

#[test]
fn the_font_size_is_the_setting_plus_the_change() {
    assert_eq!(size(12., 0), 12.);
    assert_eq!(size(12., 3), 15.);
    assert_eq!(size(12., -4), 8.);
    assert_eq!(size(14.5, 2), 16.5);
}

#[test]
fn the_font_size_stays_from_6_to_72() {
    assert_eq!(size(12., -100), 6.);
    assert_eq!(size(12., 100), 72.);
    assert_eq!(size(72., 10), 72.);
}

#[test]
fn increasing_and_decreasing_move_the_change_by_1() {
    assert_eq!(increase(12., 0), 1);
    assert_eq!(increase(12., 4), 5);
    assert_eq!(decrease(12., 0), -1);
    assert_eq!(decrease(12., -4), -5);
}

#[test]
fn a_command_that_would_pass_a_limit_does_nothing() {
    assert_eq!(increase(12., 60), 60);
    assert_eq!(decrease(12., -6), -6);
    assert_eq!(increase(72., 0), 0);
    assert_eq!(decrease(6., 0), 0);
}

#[test]
fn the_size_can_reach_each_limit() {
    assert_eq!(increase(12., 59), 60);
    assert_eq!(size(12., 60), 72.);
    assert_eq!(decrease(12., -5), -6);
    assert_eq!(size(12., -6), 6.);
}

/// An edit of `font.size` keeps the change, so the sum may pass a limit. The next command
/// then starts from the size that shows, and moves it by 1.
#[test]
fn after_an_edit_pushes_the_sum_past_a_limit_a_command_still_moves_the_shown_size() {
    // The setting is 70 and the change 49, so the sum 119 shows as 72.
    assert_eq!(size(70., 49), 72.);
    assert_eq!(decrease(70., 49), 1);
    assert_eq!(size(70., 1), 71.);
    assert_eq!(increase(70., 49), 49);
    // The setting is 8 and the change -49, so the sum -41 shows as 6.
    assert_eq!(size(8., -49), 6.);
    assert_eq!(increase(8., -49), -1);
    assert_eq!(decrease(8., -49), -49);
}

#[test]
fn a_fractional_setting_keeps_the_change_in_whole_pixels() {
    assert_eq!(increase(14.5, 0), 1);
    assert_eq!(size(14.5, 1), 15.5);
    assert_eq!(decrease(14.5, 1), 0);
}

#[test]
fn the_layout_scales_with_the_font_size_divided_by_12() {
    assert_eq!(scale(12.), 1.);
    assert_eq!(scale(24.), 2.);
    assert_eq!(scale(6.), 0.5);
}

#[test]
fn the_toolbar_is_never_below_40_pixels() {
    assert_eq!(toolbar_height(12.), 40.);
    assert_eq!(toolbar_height(6.), 40.);
    assert_eq!(toolbar_height(24.), 80.);
}

/// The window buttons' middle stays on the toolbar's middle at every font size
/// (`docs/design.md`, Look), so they move down by half of what the toolbar grew, and not at
/// all below the default size, where the toolbar keeps its 40 pixels.
#[test]
fn the_window_buttons_move_down_by_half_of_what_the_toolbar_grew() {
    assert_eq!(window_buttons_shift(12.), 0.);
    assert_eq!(window_buttons_shift(6.), 0.);
    assert!((window_buttons_shift(16.) - 20. / 3.).abs() < 1e-4);
    for size in 6..=72 {
        let size = size as f32;
        let middle_above_buttons = toolbar_height(size) / 2. - window_buttons_shift(size);
        assert!(
            (middle_above_buttons - TOOLBAR_MINIMUM / 2.).abs() < 1e-4,
            "at {size}"
        );
    }
}
