//! Tests of the images that sixel strings put in a terminal.

use super::*;

/// The red, green, blue and alpha of the pixel at `x` and `y` of `image`.
fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    image.bytes[at..at + 4].try_into().unwrap()
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[test]
fn a_sixel_image_with_two_colors_shows_at_the_cursor_and_moves_the_cursor_below_it() {
    let mut terminal = Terminal::new();
    terminal.print(b"ab");
    // Two pixels wide and 18 high by its raster attributes, which is two rows of character
    // cells of 16 pixels. The last band draws only its first two rows, and the second color
    // goes over the first there.
    terminal.print(b"\x1bP0;1;0q\"1;1;2;18#1;2;100;0;0#2;2;0;0;100#1!2~-#2~~-#1@@$#2BB\x1b\\");

    let shown = terminal
        .shown_at(0, 2)
        .expect("the cell at the cursor shows the image");
    let image = shown.image;
    assert_eq!(image.format, Format::Rgba);
    assert_eq!((image.width, image.height), (2, 18));
    assert_eq!(pixel(image, 0, 0), RED);
    assert_eq!(pixel(image, 1, 5), RED);
    assert_eq!(pixel(image, 1, 6), BLUE);
    assert_eq!(pixel(image, 0, 11), BLUE);
    assert_eq!(pixel(image, 0, 12), BLUE);
    assert_eq!(pixel(image, 1, 13), BLUE);
    assert_eq!(pixel(image, 0, 14), CLEAR);
    assert_eq!(pixel(image, 1, 17), CLEAR);
    assert_eq!((shown.placement.columns, shown.placement.rows), (1, 2));
    assert_eq!(terminal.shown_at(1, 2).map(|shown| shown.row), Some(1));
    assert_eq!(terminal.shown_at(0, 3), None);
    assert_eq!(terminal.cursor(), (2, 2));
}

#[test]
fn a_sixel_image_after_text_that_fills_the_line_starts_on_the_next_line() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    // Three pixels wide and six high, which fit in one character cell.
    terminal.print(b"\x1bPq#1;2;100;0;0#1!3~\x1b\\");

    assert_eq!(terminal.shown_at(0, 19), None);
    assert!(terminal.shown_at(1, 0).is_some());
    assert_eq!(terminal.cursor(), (2, 0));
}

#[test]
fn a_sixel_image_after_text_that_fills_the_line_joins_that_line_when_a_resize_widens_the_terminal()
{
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    terminal.print(b"\x1bPq#1;2;100;0;0#1!3~\x1b\\");
    terminal.resize_to(30);

    assert_eq!(terminal.shown_columns(0, 20..21), [Some(0)]);
}

#[test]
fn a_sixel_image_without_raster_attributes_takes_its_size_from_its_sixels_and_reads_hls() {
    let mut terminal = Terminal::new();
    // DEC's hue 120 is red. The sixel `@` sets only the top row of its band.
    terminal.print(b"\x1bPq#1;1;120;50;100#1!3@\x1b\\");

    let image = terminal.shown_at(0, 0).expect("the image shows").image;
    assert_eq!((image.width, image.height), (3, 1));
    assert_eq!(pixel(image, 2, 0), RED);
    assert_eq!(terminal.cursor(), (1, 0));
}

#[test]
fn a_hue_past_360_degrees_turns_round_the_circle_again() {
    let mut terminal = Terminal::new();
    // 4294967160 is 120 degrees past a whole number of turns, so it is red, as 120 is.
    terminal.print(b"\x1bPq#1;1;4294967160;50;100#1@\x1b\\");

    let image = terminal.shown_at(0, 0).expect("the image shows").image;
    assert_eq!(pixel(image, 0, 0), RED);
}

#[test]
fn the_pixels_that_no_sixel_sets_take_color_register_0_unless_the_second_parameter_is_1() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1bP0;0q\"1;1;2;2#0;2;0;0;100#1;2;100;0;0#1@\x1b\\");

    let image = terminal.shown_at(0, 0).expect("the image shows").image;
    assert_eq!(pixel(image, 0, 0), RED);
    assert_eq!(pixel(image, 1, 0), BLUE);
    assert_eq!(pixel(image, 0, 1), BLUE);
}

#[test]
fn a_device_control_string_that_isnt_sixel_shows_nothing() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1bP1;1|17/ab\x1b\\\x1bP$qm\x1b\\x");

    assert_eq!(terminal.images.count(), 0);
    assert_eq!(terminal.cursor(), (0, 1));
}

#[test]
fn the_shell_host_sends_a_sixel_string_on_unchanged() {
    let mut terminal = Terminal::new();
    let output = b"a\x1bPq#1;2;100;0;0~\x1b\\b";
    let advanced = terminal.images.advance(
        &mut terminal.parser,
        &mut terminal.term,
        output,
        Forwarding::On,
    );

    assert_eq!(advanced.forward.as_deref(), Some(&output[..]));
}

#[test]
fn a_sixel_image_that_reaches_past_its_first_band_keeps_the_pixels_it_drew_before() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1bP0;1q#1;2;100;0;0!50~-#2;2;0;0;100!70~\x1b\\");

    let image = terminal.shown_at(0, 0).expect("the image shows").image;
    assert_eq!((image.width, image.height), (70, 12));
    assert_eq!(pixel(image, 49, 5), RED);
    assert_eq!(pixel(image, 50, 0), CLEAR);
    assert_eq!(pixel(image, 69, 11), BLUE);
}

#[test]
fn a_sixel_image_larger_than_the_limit_of_64_mib_shows_nothing() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1bPq\"1;1;5000;5000#1;2;100;0;0~\x1b\\");

    assert_eq!(terminal.images.count(), 0);
    assert_eq!(terminal.cursor(), (0, 0));
}

#[test]
fn a_sixel_image_whose_raster_attributes_pass_the_limit_of_64_mib_shows_nothing() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1bPq\"1;1;2;4294967295#1;2;100;0;0~\x1b\\");

    assert_eq!(terminal.images.count(), 0);
    assert_eq!(terminal.cursor(), (0, 0));
}

#[test]
fn a_delete_of_kittys_protocol_leaves_a_sixel_image_which_goes_with_its_lines() {
    for delete in [
        "a=d",
        "a=d,d=A",
        "a=d,d=z,z=0",
        "a=d,d=c",
        "a=d,d=p,x=1,y=1",
    ] {
        let mut terminal = Terminal::new();
        terminal.print(b"\x1bPq#1;2;100;0;0#1~\x1b\\");
        terminal.print(format!("\x1b[H\x1b_G{delete}\x1b\\").as_bytes());
        assert!(terminal.shown_at(0, 0).is_some(), "{delete}");

        terminal.print(&"\r\n".repeat(SCROLLBACK + 10).into_bytes());
        terminal.print(&command("a=t,f=100,i=9", &png(2, 2)));
        assert_eq!(terminal.images.count(), 1, "{delete}");
    }
}
