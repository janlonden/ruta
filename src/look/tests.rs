//! Tests of the system's lengths in `docs/design.md`, section "Look": the values defined from
//! others and the heights in whole pixels at every font size.

use super::*;

#[cfg(unix)]
mod parts;

/// The font sizes that the tests check: the default, one whose scale has a fraction of a
/// pixel in each height, and the largest that the window tests check.
const SIZES: [f32; 3] = [12., 13., 16.];

#[test]
fn a_control_is_28_high_at_the_default_font_size_and_grows_in_whole_pixels() {
    assert_eq!(control_height_at(12.), 28.);
    assert_eq!(control_height_at(13.), 30.);
    assert_eq!(control_height_at(16.), 37.);
}

#[test]
fn every_scaled_length_is_a_whole_pixel() {
    for font_size in SIZES {
        for at_default in [7., 26., 30.5, 179., 260., 580., 700.] {
            let scaled = scaled_at(at_default, font_size);
            assert_eq!(scaled, scaled.round(), "{at_default} at {font_size}");
        }
        for height in [
            control_height_at(font_size),
            bar_height_at(font_size),
            toolbar_height_at(font_size),
            title_row_height_at(font_size),
        ] {
            assert_eq!(height, height.round(), "at {font_size}");
        }
    }
}

#[test]
fn the_toolbar_is_a_control_with_8_above_and_below_it() {
    assert_eq!(toolbar_height_at(12.), 44.);
    assert_eq!(toolbar_height_at(13.), 46.);
    assert_eq!(toolbar_height_at(16.), 53.);
}

#[test]
fn the_toolbar_is_never_below_40_pixels() {
    assert_eq!(toolbar_height_at(9.), 40.);
    assert_eq!(toolbar_height_at(6.), 40.);
}

#[test]
fn a_title_row_is_a_control_and_4() {
    assert_eq!(title_row_height_at(12.), 32.);
    assert_eq!(title_row_height_at(13.), 34.);
    assert_eq!(title_row_height_at(16.), 41.);
}

#[test]
fn the_window_buttons_start_at_16_with_their_middle_on_the_toolbars_middle() {
    for size in 6..=72 {
        let font_size = size as f32;
        let position = window_buttons_position_at(font_size);
        assert_eq!(f32::from(position.x), 16., "at {font_size}");
        let middle = f32::from(position.y) + 7.;
        assert_eq!(middle, toolbar_height_at(font_size) / 2., "at {font_size}");
    }
}

#[test]
fn corners_are_concentric_with_the_corner_around_them() {
    // The window's corner of 16 less the 8 between the window's edge and a terminal.
    assert_eq!(TERMINAL_CORNER, 8.);
    // A box's corner of 12 less the 4 between its edge and its rows.
    assert_eq!(ROW_CORNER, 8.);
}

#[test]
fn terminals_are_8_apart_and_8_from_the_windows_edges() {
    assert_eq!(2. * GAP, 8.);
    assert_eq!(SIDEBAR_INSET, 8.);
}
