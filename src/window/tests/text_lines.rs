//! Screenshot tests of the lines that SGR draws through and under text.

use super::*;
use crate::colors::Theme;
use crate::look::TEXT_LINE_THICKNESS;

#[test]
fn a_strikethrough_on_spaces_draws_a_line_across_their_character_cells() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-struck-spaces"));
    let red = Theme::light().ansi[1];
    print(
        &mut cx,
        window,
        "\x1b[?25l\x1b[2J\x1b[5;3H\x1b[31;9m     \x1b[0m\x1b[H",
    );
    let image = screenshot(&mut cx, window);
    dump(&image, "struck-spaces");

    assert!(
        area_has(&image, 0.0..480.0, 0.0..240.0, is(red)),
        "no pixel has the color of the strikethrough"
    );
    let (xs, ys) = extent(&image, red);
    let character_cell_width = 7.0 * SCALE;
    assert!(
        xs.len() as f32 > 4.0 * character_cell_width,
        "the line spans {xs:?}, less than the five spaces"
    );
    assert!(
        ys.len() as f32 <= TEXT_LINE_THICKNESS * SCALE,
        "the line is {ys:?} high"
    );
}
