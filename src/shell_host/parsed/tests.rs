//! Tests of what the shell host's parsed terminal keeps for the next connect: the bell and the
//! images.

use alacritty_terminal::index::{Column, Line};

use super::super::output_state::OutputState;
use super::*;
use crate::images;
use crate::testing;

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// A bell inside a synchronized update rings when the update ends. A connect that ends it
/// rings it in no window: the state carries no bell, and a window that received the bytes
/// holds them in its own update until a deadline after the shell host's. So the window that
/// connects counts it, as `docs/design.md` (Windows and quitting) asks for a bell that no
/// window received.
#[test]
fn a_bell_in_a_synchronized_update_that_a_connect_ends_sets_the_attention_mark() {
    for delivery in [Delivery::Sent, Delivery::Kept] {
        let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
        terminal.advance(b"\x1b[?2026hbefore the bell\x07", delivery);
        assert!(
            terminal.take_replay().bell,
            "after output that was {delivery:?}"
        );
        assert!(
            !terminal.take_replay().bell,
            "at a second connect after {delivery:?}"
        );
    }
}

/// A notification sequence counts as a bell for the attention mark (`docs/design.md`,
/// Notifications), so one in output that no window received sets the mark at the next
/// connect. The replay carries no text, and the window posts what a bell posts.
#[test]
fn a_notification_sequence_that_no_window_received_sets_the_attention_mark_at_the_next_connect() {
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(b"\x1b]777;notify;Claude", Delivery::Kept);
    terminal.advance(b" Code;Waiting\x07", Delivery::Kept);
    assert!(terminal.take_replay().bell);
    assert!(!terminal.take_replay().bell, "at a second connect");

    terminal.advance(b"\x1b]9;Done\x1b\\", Delivery::Sent);
    assert!(
        !terminal.take_replay().bell,
        "after output that a window received"
    );
}

/// The shell host looks at the bell after every read, so what a window received leaves nothing
/// for a later read, also when a bell and a notification sequence come in one read.
#[test]
fn each_read_counts_for_the_attention_mark_by_whether_a_window_received_that_read() {
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(b"\x07\x1b]9;Done\x07", Delivery::Sent);
    terminal.advance(b"text", Delivery::Kept);
    assert!(!terminal.take_replay().bell, "a window received both");

    terminal.advance(b"\x07", Delivery::Kept);
    terminal.advance(b"\x1b]9;Done\x07", Delivery::Sent);
    terminal.advance(b"text", Delivery::Sent);
    assert!(terminal.take_replay().bell, "no window received the bell");
}

/// The shell host sets the mark for the OSC 99 notifications that a window would post: once
/// the last part arrives, and only when a part had text.
#[test]
fn an_osc_99_notification_sets_the_attention_mark_once_its_last_part_with_text_arrives() {
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(b"\x1b]99;i=1:d=1:a=focus;\x1b\\", Delivery::Kept);
    assert!(!terminal.take_replay().bell, "after a part without text");
    terminal.advance(b"\x1b]99;i=2:d=0:p=title;Claude Code\x1b\\", Delivery::Kept);
    assert!(!terminal.take_replay().bell, "while its parts wait");
    terminal.advance(b"\x1b]99;i=2:d=1:a=focus;\x1b\\", Delivery::Kept);
    assert!(terminal.take_replay().bell, "after its last part");
}

/// A PNG file of 2 by 2 pixels.
fn png() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Whether a window's output state that reads `bytes` shows an image in its character cell at
/// `line` and `column`.
fn window_shows_image(bytes: &[u8], line: i32, column: usize) -> bool {
    let (state, _events) = OutputState::new(SIZE, crate::config::SCROLLBACK_LINES);
    state.state_writer().write(bytes);
    let (term, images) = state.locked();
    images
        .shown(&term.grid()[Line(line)][Column(column)])
        .is_some()
}

fn transmit(controls: &str, data: &[u8]) -> Vec<u8> {
    let mut command = format!("\x1b_G{controls};").into_bytes();
    command.extend_from_slice(images::base64_of(data).as_bytes());
    command.extend_from_slice(b"\x1b\\");
    command
}

#[test]
fn the_state_rebuilds_the_images_on_the_screen_and_in_the_scrollback() {
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(&transmit("a=T,f=100,i=1", &png()), Delivery::Kept);
    terminal.advance(&"\r\n".repeat(30).into_bytes(), Delivery::Kept);
    terminal.advance(b"text ", Delivery::Kept);
    terminal.advance(&transmit("a=T,f=100,i=2", &png()), Delivery::Kept);

    let state = terminal.take_replay().state;
    let top = -(30 - i32::from(SIZE.lines) + 1);
    assert!(
        window_shows_image(&state, top, 0),
        "the image in the scrollback"
    );
    assert!(
        window_shows_image(&state, i32::from(SIZE.lines) - 1, 5),
        "the image on the screen"
    );
}

#[test]
fn a_transmission_by_file_reaches_the_window_as_the_data_of_the_file() {
    let folder = testing::folder("parsed-image-file");
    let path = folder.join("image.png");
    std::fs::write(&path, png()).unwrap();
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    let command = transmit("a=T,f=100,t=f,i=1", path.to_string_lossy().as_bytes());

    let forward = terminal
        .advance(&command, Delivery::Sent)
        .forward
        .into_owned();
    assert!(window_shows_image(&forward, 0, 0));
    assert!(path.exists(), "a file that isn't temporary stays");
}

#[test]
fn a_temporary_file_that_the_protocol_names_is_deleted_after_the_read() {
    let path = std::env::temp_dir().join(format!(
        "tty-graphics-protocol-ruta-test-{}.png",
        std::process::id()
    ));
    std::fs::write(&path, png()).unwrap();
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    let command = transmit("a=T,f=100,t=t,i=1", path.to_string_lossy().as_bytes());

    let forward = terminal
        .advance(&command, Delivery::Sent)
        .forward
        .into_owned();
    assert!(window_shows_image(&forward, 0, 0));
    assert!(!path.exists());
}

#[test]
fn an_inline_file_of_iterm2_reaches_the_window_and_the_state_keeps_it() {
    let mut command = b"\x1b]1337;File=inline=1:".to_vec();
    command.extend_from_slice(images::base64_of(&png()).as_bytes());
    command.push(0x07);
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);

    let forward = terminal
        .advance(&command, Delivery::Sent)
        .forward
        .into_owned();
    assert!(window_shows_image(&forward, 0, 0));
    assert!(window_shows_image(&terminal.take_replay().state, 0, 0));
}

#[test]
fn an_image_on_a_blank_line_that_the_state_rebuilds_comes_back_whole_after_a_resize() {
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(&transmit("a=T,f=100,i=1,c=10,r=1", &png()), Delivery::Kept);
    terminal.advance(b"\r\n", Delivery::Kept);
    let (window, _events) = OutputState::new(SIZE, crate::config::SCROLLBACK_LINES);
    window.state_writer().write(&terminal.take_replay().state);

    window.resize(Size { columns: 5, ..SIZE });
    window.resize(SIZE);
    let (term, images) = window.locked();
    let row = &term.grid()[Line(0)];
    let marked = (0..10)
        .filter(|&column| images.shown(&row[Column(column)]).is_some())
        .count();
    assert_eq!(marked, 10);
    assert!(
        !String::from_utf8_lossy(&terminal.text()).contains("38;5;0"),
        "the terminal file keeps no color of the image's blank cells"
    );
}

/// What the shell host sends on of `output` to the window that is attached.
fn sent_on(terminal: &mut ParsedTerminal, output: &[u8]) -> Vec<u8> {
    terminal
        .advance(output, Delivery::Sent)
        .forward
        .into_owned()
}

#[test]
fn an_image_in_chunks_shows_in_a_window_that_attached_during_its_transfer() {
    let text = images::base64_of(&png());
    let (first, last) = text.split_at(16);
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(
        format!("\x1b_Ga=T,f=100,i=3,m=1;{first}\x1b\\").as_bytes(),
        Delivery::Kept,
    );

    let mut window = terminal.take_replay().state;
    window.extend(sent_on(
        &mut terminal,
        format!("\x1b_Gm=0;{last}\x1b\\").as_bytes(),
    ));
    assert!(window_shows_image(&window, 0, 0));
}

#[test]
fn an_inline_file_in_parts_shows_in_a_window_that_attached_between_its_parts() {
    let text = images::base64_of(&png());
    // A part may end inside a group of four characters of base64.
    let (first, last) = text.split_at(10);
    let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
    terminal.advance(
        format!("\x1b]1337;MultipartFile=inline=1;size=9\x07\x1b]1337;FilePart={first}\x07")
            .as_bytes(),
        Delivery::Kept,
    );

    let mut window = terminal.take_replay().state;
    window.extend(sent_on(
        &mut terminal,
        format!("\x1b]1337;FilePart={last}\x07\x1b]1337;FileEnd\x07").as_bytes(),
    ));
    assert!(window_shows_image(&window, 0, 0));
}
