//! Tests of the images that iTerm2's inline files (OSC 1337) put in a terminal.

use super::*;

/// An inline file of iTerm2 with the arguments `arguments` and the contents `file`, ended by
/// the bell as `imgcat` ends it.
fn inline_file(arguments: &str, file: &[u8]) -> Vec<u8> {
    let mut command = format!("\x1b]1337;File={arguments}:").into_bytes();
    command.extend_from_slice(base64::encode(file).as_bytes());
    command.push(0x07);
    command
}

#[test]
fn an_inline_png_sits_at_the_cursor_in_its_own_size_and_the_cursor_follows_it_as_text() {
    let mut terminal = Terminal::new();
    terminal.print(b"ab");
    // 16 by 32 pixels are 2 by 2 character cells of 8 by 16.
    let replies = terminal.print(&inline_file("inline=1;size=24", &png_header(16, 32)));

    assert_eq!(replies, Vec::<String>::new());
    let shown = terminal
        .shown_at(0, 2)
        .expect("the cell at the cursor shows the image");
    assert_eq!(shown.image.format, Format::Png);
    assert_eq!((shown.placement.columns, shown.placement.rows), (2, 2));
    assert!(terminal.shown_at(1, 3).is_some());
    assert_eq!(terminal.shown_at(0, 4), None);
    assert_eq!(terminal.shown_at(2, 2), None);
    assert_eq!(
        terminal.cursor(),
        (1, 4),
        "the cursor is after the image on its last row"
    );

    terminal.print(b"\r\n$ ");
    assert_eq!(
        terminal.cursor(),
        (2, 2),
        "imgcat's new line puts the prompt below the image"
    );
}

/// The columns, the rows and the drawn width and height in character cells of an inline PNG of
/// 40 by 20 pixels with `arguments`, at the top left of a terminal of 20 by 5 character cells
/// of 8 by 16 pixels.
fn placed(arguments: &str) -> (u32, u32, f32, f32) {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file(arguments, &png_header(40, 20)));
    let placement = terminal
        .shown_at(0, 0)
        .unwrap_or_else(|| panic!("{arguments} shows the image"))
        .placement;
    (
        placement.columns,
        placement.rows,
        placement.drawn.width,
        placement.drawn.height,
    )
}

#[test]
fn a_width_in_cells_pixels_or_percent_sets_the_columns_and_the_height_keeps_the_shape() {
    assert_eq!(placed("inline=1;width=4"), (4, 1, 4., 1.));
    assert_eq!(placed("inline=1;width=24px"), (3, 1, 3., 0.75));
    assert_eq!(placed("inline=1;width=50%;height=auto"), (10, 3, 10., 2.5));
}

#[test]
fn a_height_in_cells_pixels_or_percent_sets_the_rows_and_the_width_keeps_the_shape() {
    assert_eq!(placed("inline=1;height=2"), (8, 2, 8., 2.));
    assert_eq!(placed("inline=1;height=48px"), (12, 3, 12., 3.));
    assert_eq!(placed("inline=1;width=auto;height=40%"), (8, 2, 8., 2.));
}

#[test]
fn without_a_size_the_image_takes_its_own_pixels() {
    assert_eq!(placed("inline=1"), (5, 2, 5., 1.25));
    assert_eq!(placed("inline=1;width=auto;height=auto"), (5, 2, 5., 1.25));
}

#[test]
fn an_image_with_only_a_height_has_columns_enough_for_its_drawn_width() {
    let mut terminal = Terminal::new();
    // 34 by 20 pixels at a height of 16 are 27.2 pixels wide, which is 3.4 columns of 8.
    terminal.print(&inline_file("inline=1;height=1", &png_header(34, 20)));

    let placement = terminal.shown_at(0, 0).unwrap().placement;
    assert!((placement.drawn.width - 3.4).abs() < 1e-4);
    assert_eq!(placement.columns, 4);
}

#[test]
fn a_width_and_a_height_hold_the_image_with_its_shape_kept_unless_preserve_aspect_ratio_is_0() {
    assert_eq!(placed("inline=1;width=10;height=4"), (10, 4, 10., 2.5));
    assert_eq!(
        placed("inline=1;width=10;height=4;preserveAspectRatio=1"),
        (10, 4, 10., 2.5)
    );
    assert_eq!(
        placed("inline=1;width=10;height=4;preserveAspectRatio=0"),
        (10, 4, 10., 4.)
    );
}

#[test]
fn an_image_wider_than_the_columns_left_of_the_line_shrinks_to_them() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(16));
    terminal.print(&inline_file(
        "inline=1;width=8;height=4",
        &png_header(40, 20),
    ));

    let placement = terminal.shown_at(0, 16).unwrap().placement;
    assert_eq!((placement.columns, placement.rows), (4, 2));
    assert_eq!((placement.drawn.width, placement.drawn.height), (4., 1.));
    assert_eq!(
        terminal.cursor(),
        (1, 19),
        "the cursor waits at the right edge, as after text that fills the line"
    );
    terminal.print(b"y");
    assert_eq!(terminal.cursor(), (2, 1));
}

#[test]
fn an_inline_file_after_text_that_fills_the_line_joins_that_line_when_a_resize_widens_the_terminal()
{
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    // 16 by 16 pixels are 2 by 1 character cells of 8 by 16.
    terminal.print(&inline_file("inline=1", &png_header(16, 16)));
    terminal.resize_to(30);

    assert_eq!(terminal.shown_columns(0, 20..22), [Some(0), Some(1)]);
}

#[test]
fn an_image_that_shrinks_to_the_right_edge_is_as_wide_as_the_columns_to_it() {
    let mut terminal = Terminal::new();
    // 200 by 22 pixels are 25 columns of 8. Shrunk to 20 columns, the image is 17.6 pixels
    // high, which is 1.1 rows of 16.
    terminal.print(&inline_file("inline=1", &png_header(200, 22)));

    let placement = terminal.shown_at(0, 0).unwrap().placement;
    assert_eq!((placement.columns, placement.rows), (20, 2));
    assert!((placement.drawn.width - 20.).abs() < 1e-4);
    assert!((placement.drawn.height - 1.1).abs() < 1e-4);
}

#[test]
fn a_download_draws_nothing_and_keeps_nothing() {
    let mut terminal = Terminal::new();
    for arguments in ["inline=0", "name=YS5wbmc=;size=24"] {
        terminal.print(&inline_file(arguments, &png_header(16, 16)));
        assert_eq!(terminal.images.count(), 0, "{arguments}");
        assert_eq!(terminal.shown_at(0, 0), None, "{arguments}");
        assert_eq!(terminal.cursor(), (0, 0), "{arguments}");
    }
}

#[test]
fn an_image_after_text_that_fills_the_line_starts_on_the_next_line() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    terminal.print(&inline_file("inline=1", &png_header(16, 16)));

    assert!(terminal.shown_at(1, 0).is_some());
    assert_eq!(terminal.shown_at(0, 19), None);
}

/// The start of a JPEG file of `width` by `height` pixels up to its start of frame, which is
/// all that the terminal reads of one, with an Exif orientation when `orientation` names one.
fn jpeg_header(width: u16, height: u16, orientation: Option<u16>) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8];
    // A JFIF segment, which the terminal skips.
    bytes.extend_from_slice(&[0xff, 0xe0, 0, 16]);
    bytes.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    if let Some(orientation) = orientation {
        // Big-endian TIFF data with one directory of one entry, a SHORT.
        let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
        exif.extend_from_slice(&orientation.to_be_bytes());
        exif.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        bytes.extend_from_slice(&[0xff, 0xe1]);
        bytes.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
        bytes.extend_from_slice(&exif);
    }
    bytes.extend_from_slice(&[0xff, 0xc0, 0, 17, 8]);
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    bytes
}

/// A GIF file of one red pixel with `frames` frames.
fn gif(frames: usize) -> Vec<u8> {
    let mut bytes = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0".to_vec();
    for _ in 0..frames {
        bytes.extend_from_slice(b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0");
    }
    bytes.push(0x3b);
    bytes
}

#[test]
fn a_jpeg_takes_the_size_of_its_start_of_frame_turned_by_its_exif_orientation() {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file("inline=1", &jpeg_header(40, 20, None)));
    let shown = terminal.shown_at(0, 0).unwrap();
    assert_eq!(shown.image.format, Format::Jpeg);
    assert_eq!((shown.image.width, shown.image.height), (40, 20));

    terminal.print(b"\r\n");
    terminal.print(&inline_file("inline=1", &jpeg_header(40, 20, Some(6))));
    let shown = terminal.shown_at(2, 0).unwrap();
    assert_eq!((shown.image.width, shown.image.height), (20, 40));
}

#[test]
fn a_gif_keeps_only_its_first_frame() {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file("inline=1", &gif(3)));
    let shown = terminal.shown_at(0, 0).unwrap();
    assert_eq!(shown.image.format, Format::Gif);
    assert_eq!((shown.image.width, shown.image.height), (1, 1));
    assert_eq!(shown.image.bytes[..], gif(1)[..]);
}

#[test]
fn a_file_that_holds_no_png_jpeg_or_gif_draws_nothing() {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file("inline=1", b"just some text\n"));
    terminal.print(&inline_file("inline=1", &gif(0)));
    assert_eq!(terminal.images.count(), 0);
    assert_eq!(terminal.cursor(), (0, 0));
}

#[test]
fn the_state_of_the_terminal_rebuilds_a_jpeg_and_a_gif() {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file("inline=1", &jpeg_header(16, 16, None)));
    terminal.print(&inline_file("inline=1", &gif(1)));

    let mut window = Terminal::new();
    window.print(&terminal.images.state());
    let formats: Vec<Format> = window
        .images
        .keys()
        .map(|key| window.images.image(key).unwrap().format)
        .collect();
    assert_eq!(formats, vec![Format::Jpeg, Format::Gif]);
}

/// The end of a multipart file of iTerm2.
const FILE_END: &[u8] = b"\x1b]1337;FileEnd\x07";

/// The strings of a multipart file of iTerm2 with the arguments `arguments` and the contents
/// `file`, its base64 cut into parts of `part` characters, as `imgcat` sends a file without
/// `-l`.
fn multipart_file(arguments: &str, file: &[u8], part: usize) -> Vec<u8> {
    let parts = base64::encode(file)
        .as_bytes()
        .chunks(part)
        .flat_map(|chunk| [b"\x1b]1337;FilePart=", chunk, b"\x07"].concat())
        .collect::<Vec<u8>>();
    [
        format!("\x1b]1337;MultipartFile={arguments}\x07").as_bytes(),
        &parts,
        FILE_END,
    ]
    .concat()
}

#[test]
fn a_multipart_file_shows_its_image_at_the_cursor_once_it_ends() {
    let mut terminal = Terminal::new();
    let file = multipart_file("inline=1;size=24", &png_header(16, 32), 8);
    let (parts, end) = file.split_at(file.len() - FILE_END.len());

    assert_eq!(terminal.print(parts), Vec::<String>::new());
    assert_eq!(terminal.shown_at(0, 0), None, "the file hasn't ended yet");
    terminal.print(end);
    let shown = terminal
        .shown_at(0, 0)
        .expect("the cell at the cursor shows the image");
    assert_eq!((shown.placement.columns, shown.placement.rows), (2, 2));
    assert_eq!(terminal.cursor(), (1, 2));
}

#[test]
fn a_multipart_file_split_across_reads_shows_its_image() {
    let mut terminal = Terminal::new();
    // Parts of 6 characters end inside a group of four base64 characters.
    let file = multipart_file("inline=1;width=3", &png_header(16, 32), 6);
    for byte in &file {
        terminal.print(std::slice::from_ref(byte));
    }
    let shown = terminal.shown_at(0, 0).expect("the image shows");
    assert_eq!(shown.placement.columns, 3);
}

#[test]
fn a_window_that_connects_during_a_multipart_file_at_the_bound_ends_as_the_shell_host_does() {
    // About 6 KiB of file fills a string of 8 KiB in base64, so the multipart files in this
    // range hold their parts or drop them close to the bound.
    let outcomes: Vec<_> = (6100..=6150)
        .map(|length| {
            let file = multipart_file("inline=1", &padded(&png_header(16, 32), length), 4000);
            let parts = &file[..file.len() - FILE_END.len()];
            let [shell_host, window] = after_a_connect(&[parts], FILE_END);
            assert_eq!(window, shell_host, "a file of {length} bytes");
            shell_host
        })
        .collect();
    assert!(
        outcomes.iter().any(|(_, count, _)| *count == 1),
        "a file under the bound draws its image"
    );
    assert!(
        outcomes.iter().any(|(_, count, _)| *count == 0),
        "a file past the bound draws nothing"
    );
}

#[test]
fn a_file_end_or_a_file_part_without_a_multipart_file_draws_nothing() {
    let mut terminal = Terminal::new();
    let replies = terminal.print(&[b"\x1b]1337;FilePart=AAAA\x07", FILE_END].concat());

    assert_eq!(replies, Vec::<String>::new());
    assert_eq!(terminal.shown_at(0, 0), None);
    assert_eq!(terminal.images.count(), 0);
    assert_eq!(terminal.cursor(), (0, 0));
}

#[test]
fn a_delete_of_kittys_protocol_leaves_an_inline_file() {
    let mut terminal = Terminal::new();
    terminal.print(&inline_file("inline=1", &png_header(8, 16)));
    terminal.print(b"\x1b_Ga=d,d=A\x1b\\");

    assert!(terminal.shown_at(0, 0).is_some());
}
