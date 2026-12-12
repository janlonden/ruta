//! Tests of the images that Kitty's graphics protocol puts in a terminal, driven through the
//! output that a program writes.

use std::ops::Range;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::store::Format;
use super::*;
use crate::output_reader::new_term;
use crate::terminal_size::Size;

/// The lines of scrollback of the terminals of these tests.
const SCROLLBACK: usize = 100;

const SIZE: Size = Size {
    columns: 20,
    lines: 5,
    cell_width: 8,
    cell_height: 16,
};

/// A terminal of `SIZE` with its images, as a window or the shell host keeps them.
struct Terminal {
    term: Term<VoidListener>,
    parser: Processor<StdSyncHandler>,
    images: Images,
}

impl Terminal {
    fn new() -> Terminal {
        Terminal {
            term: new_term(SIZE, SCROLLBACK, VoidListener),
            parser: Processor::new(),
            images: Images::new(SIZE, no_files),
        }
    }

    /// Parses `output` as a program's, and returns the replies to the program.
    fn print(&mut self, output: &[u8]) -> Vec<String> {
        self.images
            .advance(&mut self.parser, &mut self.term, output, Forwarding::Off)
            .replies
    }

    /// What the character cell at `line` and `column` of the screen shows of an image.
    fn shown_at(&self, line: i32, column: usize) -> Option<Shown<'_>> {
        self.images
            .shown(&self.term.grid()[Line(line)][Column(column)])
    }

    fn cursor(&self) -> (i32, usize) {
        let point = self.term.grid().cursor.point;
        (point.line.0, point.column.0)
    }

    /// Changes the terminal to `columns` columns, as a resize of its terminal does.
    fn resize_to(&mut self, columns: u16) {
        let size = Size { columns, ..SIZE };
        crate::output_reader::resize(&mut self.term, &mut self.images, size);
    }

    /// The columns of the placement that the character cells of `columns` on `line` show.
    fn shown_columns(&self, line: i32, columns: Range<usize>) -> Vec<Option<u32>> {
        columns
            .map(|column| self.shown_at(line, column).map(|shown| shown.column))
            .collect()
    }
}

/// A PNG file of `width` by `height` pixels, all red.
fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba([255, 0, 0, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// The header of a PNG file of `width` by `height` pixels, which is all that the terminal
/// reads of one. The window decodes the rest.
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes
}

/// The Kitty graphics command with the control data `controls` and the data `data`.
fn command(controls: &str, data: &[u8]) -> Vec<u8> {
    let mut command = format!("\x1b_G{controls};").into_bytes();
    command.extend_from_slice(base64::encode(data).as_bytes());
    command.extend_from_slice(b"\x1b\\");
    command
}

#[test]
fn a_transmit_and_display_of_a_png_places_it_at_the_cursor_and_moves_the_cursor_past_it() {
    let mut terminal = Terminal::new();
    terminal.print(b"ab");
    let replies = terminal.print(&command("a=T,f=100,i=7", &png(2, 2)));

    assert_eq!(replies, vec!["\x1b_Gi=7;OK\x1b\\".to_string()]);
    let shown = terminal
        .shown_at(0, 2)
        .expect("the cell at the cursor shows the image");
    assert_eq!((shown.column, shown.row), (0, 0));
    assert_eq!(shown.image.format, Format::Png);
    assert_eq!((shown.image.width, shown.image.height), (2, 2));
    assert_eq!(shown.placement.columns, 1);
    assert_eq!(shown.placement.rows, 1);
    assert_eq!(terminal.shown_at(0, 1), None);
    assert_eq!(terminal.shown_at(0, 3), None);
    assert_eq!(terminal.cursor(), (0, 3));
}

#[test]
fn an_image_inside_a_synchronized_update_lands_where_the_text_before_it_left_the_cursor() {
    let mut terminal = Terminal::new();
    // tmux and Neovim wrap a redraw in a synchronized update, which vte holds back until it
    // ends, so the text before the image would reach the terminal after it.
    terminal.print(b"\x1b[?2026h\x1b[2;5Hab");
    terminal.print(&command("a=T,f=100,q=2", &png(2, 2)));
    terminal.print(b"cd\x1b[?2026l");

    assert!(terminal.shown_at(1, 6).is_some(), "the image follows ab");
    assert_eq!(terminal.cursor(), (1, 9));
}

#[test]
fn a_transmission_in_chunks_shows_the_image_once_the_last_chunk_comes() {
    let mut terminal = Terminal::new();
    let text = base64::encode(&png(2, 2));
    let chunks: Vec<&str> = text
        .as_bytes()
        .chunks(16)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    let (first, rest) = chunks.split_first().unwrap();
    let (last, middle) = rest.split_last().unwrap();

    let mut replies = terminal.print(format!("\x1b_Ga=T,f=100,i=3,m=1;{first}\x1b\\").as_bytes());
    for chunk in middle {
        replies.extend(terminal.print(format!("\x1b_Gm=1;{chunk}\x1b\\").as_bytes()));
    }
    assert_eq!(replies, Vec::<String>::new());
    assert_eq!(terminal.shown_at(0, 0), None);

    let replies = terminal.print(format!("\x1b_Gm=0;{last}\x1b\\").as_bytes());
    assert_eq!(replies, vec!["\x1b_Gi=3;OK\x1b\\".to_string()]);
    assert_eq!(
        terminal.shown_at(0, 0).unwrap().image.bytes[..],
        png(2, 2)[..]
    );
}

#[test]
fn a_placement_after_text_that_fills_the_line_starts_on_the_next_line() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    terminal.print(&command("a=T,f=100,c=4,r=1", &png(2, 2)));

    assert_eq!(terminal.shown_at(0, 19), None);
    let columns: Vec<Option<u32>> = (0..4)
        .map(|column| terminal.shown_at(1, column).map(|shown| shown.column))
        .collect();
    assert_eq!(columns, [Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!(terminal.cursor(), (1, 4));
}

#[test]
fn a_placement_after_text_that_fills_the_line_joins_that_line_when_a_resize_widens_the_terminal() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    terminal.print(&command("a=T,f=100,c=4,r=1", &png(2, 2)));
    terminal.resize_to(30);

    assert_eq!(
        terminal.shown_columns(0, 20..24),
        [Some(0), Some(1), Some(2), Some(3)]
    );
}

#[test]
fn a_placement_after_text_that_fills_the_line_with_line_wrap_off_sits_in_the_last_column() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1b[?7l");
    terminal.print(&b"x".repeat(20));
    terminal.print(&command("a=T,f=100,c=4,r=1", &png(2, 2)));

    assert_eq!(terminal.shown_columns(0, 19..20), [Some(0)]);
    assert_eq!(terminal.shown_at(1, 0), None);
}

#[test]
fn a_placement_with_c_1_after_text_that_fills_the_line_leaves_the_cursor_waiting_at_the_right_edge()
{
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(20));
    terminal.print(&command("a=T,f=100,c=4,r=1,C=1", &png(2, 2)));

    assert_eq!(
        terminal.shown_columns(1, 0..4),
        [Some(0), Some(1), Some(2), Some(3)]
    );
    assert_eq!(terminal.cursor(), (0, 19));
    assert!(terminal.term.grid().cursor.input_needs_wrap);
    terminal.print(b"y");
    assert_eq!(terminal.term.grid()[Line(1)][Column(0)].c, 'y');
}

#[test]
fn a_placement_with_c_1_after_text_that_fills_the_bottom_line_leaves_the_cursor_on_that_line_as_it_scrolls()
 {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1b[5;1H");
    terminal.print(&b"x".repeat(20));
    terminal.print(&command("a=T,f=100,c=4,r=1,C=1", &png(2, 2)));

    assert_eq!(
        terminal.shown_columns(4, 0..4),
        [Some(0), Some(1), Some(2), Some(3)]
    );
    assert_eq!(terminal.cursor(), (3, 19));
    assert!(terminal.term.grid().cursor.input_needs_wrap);
}

#[test]
fn a_placement_that_reaches_the_right_edge_is_cut_there_and_moves_the_cursor_to_the_next_line() {
    let mut terminal = Terminal::new();
    terminal.print(&b"x".repeat(18));
    terminal.print(&command("a=T,f=100,c=4,r=2", &png(2, 2)));

    assert!(terminal.shown_at(1, 19).is_some());
    assert_eq!(terminal.shown_at(1, 0), None);
    assert_eq!(terminal.cursor(), (2, 0));
}

/// The longest string that the scanner of `terminal_with_short_strings` keeps.
const SHORT_STRING: usize = 8 * 1024;

/// A terminal whose scanner keeps strings of at most `SHORT_STRING` bytes, so its transmissions
/// in chunks hold at most about 6 KiB of data and a test passes that bound with little data.
fn terminal_with_short_strings() -> Terminal {
    let mut terminal = Terminal::new();
    terminal.images.graphics.longest_string = SHORT_STRING;
    terminal
}

/// What `after` makes in a shell host's terminal that read `before`, and in a window that
/// connected in between and read the state of that terminal: the replies, the number of images
/// and the cursor, the shell host's first. Both terminals keep strings of at most
/// `SHORT_STRING` bytes.
fn after_a_connect(before: &[&[u8]], after: &[u8]) -> [(Vec<String>, usize, (i32, usize)); 2] {
    let mut shell_host = terminal_with_short_strings();
    for output in before {
        shell_host.print(output);
    }
    let mut window = terminal_with_short_strings();
    window.print(&shell_host.images.state());
    [shell_host, window].map(|mut terminal| {
        let replies = terminal.print(after);
        (replies, terminal.images.count(), terminal.cursor())
    })
}

/// `bytes`, then zeros up to `length` bytes.
fn padded(bytes: &[u8], length: usize) -> Vec<u8> {
    let mut padded = bytes.to_vec();
    padded.resize(length, 0);
    padded
}

/// A chunk of Kitty's protocol with the control data `controls` and 3 KiB of data.
fn chunk_of_3_kib(controls: &str) -> Vec<u8> {
    format!("\x1b_G{controls};{}\x1b\\", "A".repeat(4096)).into_bytes()
}

#[test]
fn a_transmission_in_chunks_whose_data_passes_the_limit_is_dropped_and_its_last_chunk_gets_efbig() {
    let mut terminal = terminal_with_short_strings();
    let mut replies = terminal.print(&chunk_of_3_kib("a=T,f=100,i=1,m=1"));
    for _ in 0..30 {
        replies.extend(terminal.print(&chunk_of_3_kib("m=1")));
    }
    assert_eq!(replies, Vec::<String>::new());
    let transfer = terminal.images.graphics.transfer.as_ref();
    assert_eq!(
        transfer.map(|transfer| &transfer.data),
        Some(&TransferData::Dropped),
        "the transfer reads its chunks to the last and holds none of their data"
    );

    let replies = terminal.print(&chunk_of_3_kib("m=0"));
    assert_eq!(
        replies,
        vec!["\x1b_Gi=1;EFBIG:too much data in the transmission\x1b\\".to_string()]
    );
    assert!(terminal.images.graphics.transfer.is_none());
    assert_eq!(terminal.images.count(), 0);
}

#[test]
fn a_window_that_connects_during_a_dropped_transmission_drops_the_rest_of_it_too() {
    let mut shell_host = terminal_with_short_strings();
    shell_host.print(&chunk_of_3_kib("a=T,f=100,i=1,m=1"));
    shell_host.print(&chunk_of_3_kib("m=1"));
    shell_host.print(&chunk_of_3_kib("m=1"));
    let mut window = terminal_with_short_strings();
    window.print(&shell_host.images.state());

    let last = chunk_of_3_kib("m=0");
    let replies = shell_host.print(&last);
    assert_eq!(window.print(&last), replies);
    assert!(replies[0].contains("EFBIG"));
}

#[test]
fn a_window_that_connects_during_a_transmission_in_chunks_at_the_bound_ends_as_the_shell_host_does()
{
    // About 6 KiB of data fills a string of 8 KiB in base64, so the transfers in this range
    // hold their data or drop it close to the bound.
    let outcomes: Vec<_> = (6100..=6150)
        .map(|length| {
            let data = padded(&png_header(2, 2), length);
            let (first, rest) = data.split_at(3 * 1024);
            let chunks = [command("a=T,f=100,i=1,m=1", first), command("m=1", rest)];
            let [shell_host, window] =
                after_a_connect(&[&chunks[0], &chunks[1]], &command("m=0", &[]));
            assert_eq!(window, shell_host, "{length} bytes of data");
            shell_host
        })
        .collect();
    assert!(
        outcomes.iter().any(|(_, count, _)| *count == 1),
        "a transfer under the bound draws its image"
    );
    assert!(
        outcomes
            .iter()
            .any(|(replies, _, _)| replies.iter().any(|reply| reply.contains("EFBIG"))),
        "a transfer past the bound gets EFBIG"
    );
}

#[test]
fn a_first_chunk_whose_control_data_leaves_no_room_for_the_transfer_gets_efbig_and_starts_none() {
    // The commas fill the string of the first chunk to the scanner's longest, and the
    // protocol skips the empty pairs between them.
    let controls = "a=T,f=100,i=1,m=1";
    let first = format!(
        "\x1b_G{controls}{};\x1b\\",
        ",".repeat(SHORT_STRING - controls.len() - 2)
    )
    .into_bytes();
    let mut terminal = terminal_with_short_strings();
    assert_eq!(
        terminal.print(&first),
        vec!["\x1b_Gi=1;EFBIG:too much data in the transmission\x1b\\".to_string()]
    );
    assert!(terminal.images.graphics.transfer.is_none());

    let [shell_host, window] = after_a_connect(&[&first], &command("m=0", &[]));
    assert_eq!(window, shell_host);
}

#[test]
fn a_delete_by_id_takes_the_placement_away_and_keeps_the_image_until_an_uppercase_delete() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=5,q=1", &png(2, 2)));
    assert!(terminal.shown_at(0, 0).is_some());

    terminal.print(b"\x1b_Ga=d,d=i,i=5\x1b\\");
    assert_eq!(terminal.shown_at(0, 0), None);
    assert_eq!(terminal.images.count(), 1);

    terminal.print(b"\r\n");
    assert_eq!(
        terminal.print(b"\x1b_Ga=p,i=5\x1b\\"),
        vec!["\x1b_Gi=5;OK\x1b\\".to_string()]
    );
    assert!(terminal.shown_at(1, 0).is_some());

    terminal.print(b"\x1b_Ga=d,d=I,i=5\x1b\\");
    assert_eq!(terminal.shown_at(1, 0), None);
    assert_eq!(terminal.images.count(), 0);
    assert_eq!(
        terminal.print(b"\x1b_Ga=p,i=5\x1b\\"),
        vec!["\x1b_Gi=5;ENOENT:no image with this id or number\x1b\\".to_string()]
    );
}

#[test]
fn a_delete_at_a_cell_outside_the_screen_deletes_nothing() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=5,q=1", &png(2, 2)));
    // The screen has 20 columns and 5 lines, which the protocol counts from 1.
    for delete in [
        "d=p,x=21,y=1",
        "d=p,x=1,y=6",
        "d=q,x=21,y=1",
        "d=x,x=21",
        "d=y,y=6",
        "d=y,y=2147483648",
        "d=y,y=2147483649",
    ] {
        terminal.print(format!("\x1b_Ga=d,{delete}\x1b\\").as_bytes());
        assert!(terminal.shown_at(0, 0).is_some(), "{delete}");
    }
}

#[test]
fn a_query_replies_whether_the_image_loads_and_keeps_nothing() {
    let mut terminal = Terminal::new();
    let replies = terminal.print(&command("a=q,i=31,s=1,v=1,f=24", &[0, 0, 0]));
    assert_eq!(replies, vec!["\x1b_Gi=31;OK\x1b\\".to_string()]);
    assert_eq!(terminal.images.count(), 0);

    let replies = terminal.print(&command("a=q,i=32,s=2,v=2,f=24", &[0, 0, 0]));
    assert_eq!(
        replies,
        vec!["\x1b_Gi=32;ENODATA:Insufficient image data\x1b\\".to_string()]
    );
}

#[test]
fn a_transmission_without_an_id_or_a_number_gets_no_reply_and_q_keeps_replies_back() {
    let mut terminal = Terminal::new();
    assert_eq!(
        terminal.print(&command("a=T,f=100", &png(2, 2))),
        Vec::<String>::new()
    );
    assert_eq!(
        terminal.print(&command("a=T,f=100,i=1,q=1", &png(2, 2))),
        Vec::<String>::new()
    );
    assert_eq!(
        terminal.print(&command("a=T,f=100,i=2,q=2", b"no png")),
        Vec::<String>::new()
    );
    assert_eq!(
        terminal.print(&command("a=T,f=100,i=2,q=1", b"no png")),
        vec!["\x1b_Gi=2;EBADPNG:the data is not a PNG file\x1b\\".to_string()]
    );
}

#[test]
fn an_image_past_the_limit_of_64_mib_drops_the_oldest_images_first() {
    let mut terminal = Terminal::new();
    // Each image takes 16 MiB decoded.
    for id in 1..=4 {
        terminal.print(&command(
            &format!("a=t,f=100,i={id}"),
            &png_header(2048, 2048),
        ));
    }
    assert_eq!(terminal.images.count(), 4);

    terminal.print(&command("a=t,f=100,i=5", &png_header(2048, 2048)));
    let put = |terminal: &mut Terminal, id: u32| {
        terminal.print(format!("\x1b_Ga=p,i={id}\x1b\\").as_bytes())[0].contains(";OK")
    };
    assert_eq!(terminal.images.count(), 4);
    assert!(!put(&mut terminal, 1), "the oldest image is gone");
    assert!((2..=5).all(|id| put(&mut terminal, id)));
}

#[test]
fn an_image_of_the_state_of_a_terminal_that_a_program_prints_keeps_the_limit_of_64_mib() {
    let mut terminal = Terminal::new();
    let state_image = |key: u32, width: u32, height: u32| {
        format!(
            "\x1b_ruta-image;k={key},i={key},f=100,s={width},v={height},P=0;{}\x1b\\",
            base64::encode(&png_header(width, height))
        )
    };
    // Each image takes 16 MiB decoded, and the one after them alone takes more than 64 MiB.
    for key in 1..=5 {
        terminal.print(state_image(key, 2048, 2048).as_bytes());
    }
    terminal.print(state_image(9, 4097, 4096).as_bytes());

    let keys: Vec<u32> = terminal.images.keys().map(|key| key.0).collect();
    assert_eq!(keys, [2, 3, 4, 5]);
}

#[test]
fn a_terminal_whose_printed_state_names_the_last_keys_still_shows_new_images() {
    let mut terminal = Terminal::new();
    terminal.print(b"\x1b_ruta-next;k=4294967295,j=4294967295\x1b\\");
    terminal.print(&command("a=T,f=100", &png(2, 2)));
    terminal.print(&command("a=T,f=100", &png(2, 2)));

    assert_eq!(terminal.images.count(), 2);
    let first = terminal.shown_at(0, 0).expect("the first image shows");
    let second = terminal.shown_at(0, 1).expect("the second image shows");
    assert_ne!(first.key, second.key);
    assert_ne!(first.placement_key, second.placement_key);
}

#[test]
fn a_placement_of_more_rows_than_a_number_of_lines_holds_scrolls_them_all_away_at_once() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,c=1,r=4294967295", &png(2, 2)));
    // Its last row is the bottom line, and every line above holds a row of it.
    assert_eq!(terminal.cursor(), (4, 1));
    let row = |terminal: &Terminal, line| terminal.shown_at(line, 0).map(|shown| shown.row);
    assert_eq!(row(&terminal, 4), Some(4_294_967_294));
    assert_eq!(row(&terminal, 0), Some(4_294_967_290));

    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,c=1,r=2147483647,C=1", &png(2, 2)));
    assert_eq!(terminal.cursor(), (0, 0));
    assert_eq!(row(&terminal, 4), Some(4));
}

#[test]
fn an_image_on_a_blank_line_comes_back_whole_after_a_resize_narrows_and_widens_its_terminal() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=1,c=10,r=1", &png(2, 2)));
    terminal.print(b"\r\n");
    let narrow = Size { columns: 5, ..SIZE };
    crate::output_reader::resize(&mut terminal.term, &mut terminal.images, narrow);
    crate::output_reader::resize(&mut terminal.term, &mut terminal.images, SIZE);

    let grid = terminal.term.grid();
    let marked = (grid.topmost_line().0..grid.screen_lines() as i32)
        .flat_map(|line| (0..grid.columns()).map(move |column| (line, column)))
        .filter(|&(line, column)| terminal.shown_at(line, column).is_some())
        .count();
    assert_eq!(marked, 10);
}

#[test]
fn a_put_finds_no_image_whose_last_placement_has_left_the_terminal() {
    let no_image = "\x1b_Gi=1;ENOENT:no image with this id or number\x1b\\".to_string();
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=1", &png(2, 2)));
    terminal.print(b"\rX");
    assert_eq!(
        terminal.print(b"\x1b_Ga=p,i=1\x1b\\"),
        vec![no_image.clone()],
        "text wrote over the image"
    );

    let mut terminal = Terminal::new();
    terminal.print(b"\x1b[?1049h");
    terminal.print(&command("a=T,f=100,i=1", &png(2, 2)));
    terminal.print(b"\x1b[?1049l");
    assert_eq!(
        terminal.print(b"\x1b_Ga=p,i=1\x1b\\"),
        vec![no_image],
        "the program left the alternate screen"
    );
}

#[test]
fn an_image_that_keeps_a_placement_after_a_lowercase_delete_goes_with_its_last_placement() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=1,p=1", &png(2, 2)));
    terminal.print(b"\r\n\x1b_Ga=p,i=1,p=2\x1b\\");
    terminal.print(b"\x1b_Ga=d,d=i,i=1,p=1\x1b\\");
    terminal.print(&"\r\n".repeat(SCROLLBACK + 10).into_bytes());
    terminal.print(&command("a=t,f=100,i=9", &png(2, 2)));

    assert_eq!(
        terminal.print(b"\x1b_Ga=p,i=1\x1b\\"),
        vec!["\x1b_Gi=1;ENOENT:no image with this id or number\x1b\\".to_string()]
    );
}

#[test]
fn an_image_whose_lines_leave_the_scrollback_is_dropped_with_them() {
    let mut terminal = Terminal::new();
    terminal.print(&command("a=T,f=100,i=1", &png(2, 2)));
    terminal.print(&"\r\n".repeat(100).into_bytes());
    terminal.print(&command("a=t,f=100,i=2", &png(2, 2)));
    assert_eq!(
        terminal.images.count(),
        2,
        "the image is still in the scrollback"
    );

    terminal.print(&"\r\n".repeat(10_000).into_bytes());
    terminal.print(&command("a=t,f=100,i=3", &png(2, 2)));
    assert_eq!(
        terminal.images.count(),
        2,
        "only the images never placed stay"
    );
    assert!(terminal.print(b"\x1b_Ga=p,i=1\x1b\\")[0].contains("ENOENT"));
}

mod generated;
mod iterm;
mod sixel;
