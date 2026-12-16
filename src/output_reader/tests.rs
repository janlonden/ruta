//! What a window and the shell host each make of one read of a shell's output, for each kind of
//! sequence that the output can hold, what the shell host sends on to its window, and how the
//! framing finds the sequences across reads.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use alacritty_terminal::event::{Event, VoidListener};

use super::*;
use crate::images::{self, ReadFile};
use crate::shell_integration::{EndedCommand, ExitStatus};
use crate::testing;

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

const SCROLLBACK: usize = crate::config::SCROLLBACK_LINES;

/// What a window makes of a read, with what its terminal and its images show of it.
#[derive(Debug, Default, PartialEq)]
struct Window {
    /// The replies to the program.
    replies: Vec<String>,
    bell: bool,
    notification: Option<NotificationText>,
    /// The exit status of the last command that ended.
    exit_status: Option<ExitStatus>,
    images: usize,
    /// Whether the view is asked to draw.
    shown: bool,
    /// Whether a synchronized update waits for its end.
    waits: bool,
}

/// What the shell host makes of a read, with what its images hold.
#[derive(Debug, Default, PartialEq)]
struct ShellHost {
    /// Whether the read asks for the attention mark.
    attention: bool,
    folder: Option<PathBuf>,
    forward: Forward,
    images: usize,
    waits: bool,
}

/// What the shell host sends on to its window.
#[derive(Debug, Default, PartialEq)]
enum Forward {
    /// The read as the shell wrote it.
    #[default]
    AsRead,
    /// Other bytes in its place.
    Changed,
}

/// A window that is asked to draw and makes nothing else of the read.
fn drawn() -> Window {
    Window {
        shown: true,
        ..Window::default()
    }
}

/// Whether a terminal's bell rang.
#[derive(Clone, Default)]
struct Bells(Rc<Cell<bool>>);

impl EventListener for Bells {
    fn send_event(&self, event: Event) {
        if matches!(event, Event::Bell) {
            self.0.set(true);
        }
    }
}

/// A new terminal that one role of the output reader writes.
struct Terminal<R> {
    reader: OutputReader<R>,
    term: Term<Bells>,
    images: Images,
    bells: Bells,
}

impl<R> Terminal<R> {
    fn new(reader: OutputReader<R>, read_file: ReadFile) -> Terminal<R> {
        let bells = Bells::default();
        Terminal {
            reader,
            term: new_term(SIZE, 10, bells.clone()),
            images: Images::new(SIZE, read_file),
            bells,
        }
    }
}

impl Terminal<WindowRole> {
    fn of_a_window() -> Terminal<WindowRole> {
        Terminal::new(OutputReader::window(), images::no_files)
    }

    /// What the window makes of `bytes`, whose marks arrive at `now`.
    fn read_at(&mut self, bytes: &[u8], now: Instant) -> WindowRead {
        self.reader
            .read(bytes, || (&mut self.term, &mut self.images), || now)
    }
}

impl Terminal<ShellHostRole> {
    fn of_the_shell_host() -> Terminal<ShellHostRole> {
        Terminal::new(OutputReader::shell_host(), images::file::read)
    }

    fn read<'a>(&mut self, bytes: &'a [u8]) -> ShellHostRead<'a> {
        self.reader
            .read(&mut self.term, &mut self.images, bytes, || {
                self.bells.0.take()
            })
    }
}

/// What a window makes of `bytes`, its terminal's first read.
fn window_read(bytes: &[u8]) -> Window {
    let mut terminal = Terminal::of_a_window();
    let read = terminal.read_at(bytes, Instant::now());
    Window {
        replies: read.replies,
        bell: terminal.bells.0.get(),
        notification: read.notification,
        exit_status: read
            .commands
            .and_then(|commands| commands.report.last_ended())
            .map(|ended| ended.exit_status),
        images: terminal.images.count(),
        shown: read.shown,
        waits: terminal.reader.sync_deadline().is_some(),
    }
}

/// What the shell host makes of `bytes`, its terminal's first read.
fn shell_host_read(bytes: &[u8]) -> ShellHost {
    let mut terminal = Terminal::of_the_shell_host();
    let read = terminal.read(bytes);
    ShellHost {
        attention: read.attention,
        folder: read.folder,
        forward: if *read.forward == *bytes {
            Forward::AsRead
        } else {
            Forward::Changed
        },
        images: terminal.images.count(),
        waits: read.deadline.is_some(),
    }
}

/// A PNG file of 1 by 1 pixel.
fn png() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 255, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn kitty(controls: &str, data: &[u8]) -> Vec<u8> {
    let mut command = format!("\x1b_G{controls};").into_bytes();
    command.extend_from_slice(images::base64_of(data).as_bytes());
    command.extend_from_slice(b"\x1b\\");
    command
}

fn iterm_inline_file() -> Vec<u8> {
    let mut command = b"\x1b]1337;File=inline=1:".to_vec();
    command.extend_from_slice(images::base64_of(&png()).as_bytes());
    command.push(0x07);
    command
}

fn text(title: &str, body: &str) -> NotificationText {
    NotificationText {
        title: title.into(),
        body: body.into(),
    }
}

#[test]
fn each_kind_of_sequence_goes_to_the_window_or_the_shell_host_as_the_split_says() {
    let file = testing::folder("reading").join("image.png");
    std::fs::write(&file, png()).unwrap();
    let by_file = kitty("a=T,f=100,t=f,i=2", file.to_string_lossy().as_bytes());
    let rows: Vec<(&str, Vec<u8>, Window, ShellHost)> = vec![
        (
            "plain text",
            b"hello".to_vec(),
            drawn(),
            ShellHost::default(),
        ),
        (
            "an OSC 7 folder",
            b"\x1b]7;file://studio/Users/jan/code\x07".to_vec(),
            drawn(),
            ShellHost {
                folder: Some(PathBuf::from("/Users/jan/code")),
                ..ShellHost::default()
            },
        ),
        (
            "an OSC 9;9 folder",
            b"\x1b]9;9;\"C:\\Users\\jan\"\x1b\\".to_vec(),
            drawn(),
            ShellHost {
                folder: Some(PathBuf::from("C:\\Users\\jan")),
                ..ShellHost::default()
            },
        ),
        (
            "OSC 133 marks of a command that failed",
            b"\x1b]133;A\x07$ \x1b]133;B\x07\x1b]133;C\x07\x1b]133;D;1\x07".to_vec(),
            Window {
                exit_status: Some(ExitStatus::Failed(1)),
                ..drawn()
            },
            ShellHost::default(),
        ),
        (
            "a prompt of PowerShell with its marks and its folder",
            b"\x1b]133;D;0\x07\x1b]133;A\x07\x1b]9;9;\"C:\\work\"\x1b\\PS> ".to_vec(),
            Window {
                exit_status: Some(ExitStatus::Clean),
                ..drawn()
            },
            ShellHost {
                folder: Some(PathBuf::from("C:\\work")),
                ..ShellHost::default()
            },
        ),
        (
            "an image of Kitty's protocol",
            kitty("a=T,f=100,i=1", &png()),
            Window {
                replies: vec!["\x1b_Gi=1;OK\x1b\\".into()],
                images: 1,
                ..drawn()
            },
            ShellHost {
                images: 1,
                ..ShellHost::default()
            },
        ),
        (
            "an image of Kitty's protocol in a file",
            by_file,
            Window {
                replies: vec!["\x1b_Gi=2;EBADF:Failed to read image file\x1b\\".into()],
                ..drawn()
            },
            ShellHost {
                forward: Forward::Changed,
                images: 1,
                ..ShellHost::default()
            },
        ),
        (
            "a sixel image",
            b"\x1bPq#1;2;100;0;0#1~\x1b\\".to_vec(),
            Window {
                images: 1,
                ..drawn()
            },
            ShellHost {
                images: 1,
                ..ShellHost::default()
            },
        ),
        (
            "an inline file of iTerm2",
            iterm_inline_file(),
            Window {
                images: 1,
                ..drawn()
            },
            ShellHost {
                // The forward ends the command with ST, as each forwarded command ends.
                forward: Forward::Changed,
                images: 1,
                ..ShellHost::default()
            },
        ),
        (
            "an OSC 9 notification",
            b"\x1b]9;Done\x07".to_vec(),
            Window {
                notification: Some(text("", "Done")),
                ..drawn()
            },
            ShellHost {
                attention: true,
                ..ShellHost::default()
            },
        ),
        (
            "an OSC 777 notification",
            b"\x1b]777;notify;Claude Code;Waiting\x1b\\".to_vec(),
            Window {
                notification: Some(text("Claude Code", "Waiting")),
                ..drawn()
            },
            ShellHost {
                attention: true,
                ..ShellHost::default()
            },
        ),
        (
            "an OSC 99 notification in parts",
            b"\x1b]99;i=1:d=0:p=title;Claude Code\x1b\\\x1b]99;i=1:d=1:a=focus;\x1b\\".to_vec(),
            Window {
                notification: Some(text("Claude Code", "")),
                ..drawn()
            },
            ShellHost {
                attention: true,
                ..ShellHost::default()
            },
        ),
        (
            "a bell",
            b"\x07".to_vec(),
            Window {
                bell: true,
                ..drawn()
            },
            ShellHost {
                attention: true,
                ..ShellHost::default()
            },
        ),
        (
            "a synchronized update that hasn't ended",
            b"\x1b[?2026hpart of a screen".to_vec(),
            // The bytes that start the update are drawn, and the rest waits.
            Window {
                waits: true,
                ..drawn()
            },
            ShellHost {
                waits: true,
                ..ShellHost::default()
            },
        ),
    ];
    for (kind, bytes, window, shell_host) in rows {
        assert_eq!(window_read(&bytes), window, "the window, for {kind}");
        assert_eq!(
            shell_host_read(&bytes),
            shell_host,
            "the shell host, for {kind}"
        );
    }
}

/// What a window found in the sequences of reads taken in order.
#[derive(Debug, Default, PartialEq)]
struct WindowFound {
    /// The exit status of the last command that ended, as each read with a mark left it.
    exit_statuses: Vec<ExitStatus>,
    /// The count of the reads that started a command.
    starts: usize,
    notifications: Vec<NotificationText>,
}

fn window_finds(reads: &[&[u8]]) -> WindowFound {
    let mut terminal = Terminal::of_a_window();
    let reads: Vec<WindowRead> = reads
        .iter()
        .map(|read| terminal.read_at(read, Instant::now()))
        .collect();
    let commands = || reads.iter().filter_map(|read| read.commands);
    WindowFound {
        exit_statuses: commands()
            .filter_map(|commands| commands.report.last_ended())
            .map(|ended| ended.exit_status)
            .collect(),
        starts: commands().filter(|commands| commands.started).count(),
        notifications: reads
            .iter()
            .filter_map(|read| read.notification.clone())
            .collect(),
    }
}

/// What the shell host found in the sequences of reads taken in order.
#[derive(Debug, Default, PartialEq)]
struct ShellHostFound {
    /// The count of the reads that asked for the attention mark.
    attention: usize,
    folders: Vec<PathBuf>,
}

fn shell_host_finds(reads: &[&[u8]]) -> ShellHostFound {
    let mut terminal = Terminal::of_the_shell_host();
    let reads: Vec<ShellHostRead> = reads.iter().map(|read| terminal.read(read)).collect();
    ShellHostFound {
        attention: reads.iter().filter(|read| read.attention).count(),
        folders: reads.into_iter().filter_map(|read| read.folder).collect(),
    }
}

#[test]
fn a_mark_that_starts_a_command_reports_the_start_and_one_that_ends_it_the_exit_status() {
    let mut terminal = Terminal::of_a_window();
    let start = Instant::now();
    let end = start + Duration::from_secs(5);

    let started = terminal.read_at(b"\x1b]133;C\x07", start).commands.unwrap();
    assert!(started.started);
    assert_eq!(started.report.command_start(), Some(start));
    assert_eq!(started.report.last_ended(), None);

    let ended = terminal.read_at(b"\x1b]133;D;3\x07", end).commands.unwrap();
    assert!(!ended.started);
    assert_eq!(ended.report.command_start(), None);
    assert_eq!(
        ended.report.last_ended(),
        Some(EndedCommand {
            at: end,
            run_time: Some(Duration::from_secs(5)),
            exit_status: ExitStatus::Failed(3),
        })
    );
}

#[test]
fn the_marks_of_one_read_count_in_their_order() {
    let before = Instant::now();
    let now = before + Duration::from_secs(1);
    let ran = Terminal::of_a_window()
        .read_at(b"\x1b]133;C\x07\x1b]133;D;0\x07", now)
        .commands
        .unwrap();
    assert!(ran.started, "a command that ended in the same read");
    assert_eq!(ran.report.command_start(), None);
    assert!(ran.report.started_after(before));

    let next = Terminal::of_a_window()
        .read_at(b"\x1b]133;D;2\x07\x1b]133;D;4\x1b\\\x1b]133;C\x07", now)
        .commands
        .unwrap();
    assert!(next.started);
    assert_eq!(next.report.command_start(), Some(now));
    assert_eq!(
        next.report.last_ended().map(|ended| ended.exit_status),
        Some(ExitStatus::Failed(4))
    );
}

/// The view's paint waits for the terminal while a read holds it, so the read lets go of it
/// before it takes the time of the marks. A read without a mark asks for no time.
#[test]
fn a_window_takes_the_time_of_the_marks_once_it_let_go_of_the_terminal() {
    let mut reader = OutputReader::window();
    let term = RefCell::new(new_term(SIZE, 10, VoidListener));
    let images = RefCell::new(Images::new(SIZE, images::no_files));
    let terminal = || (term.borrow_mut(), images.borrow_mut());
    let read = reader.read(b"\x1b]133;A\x07$ ", terminal, || {
        assert!(term.try_borrow_mut().is_ok() && images.try_borrow_mut().is_ok());
        assert_eq!(
            term.borrow().grid().cursor.point.column.0,
            2,
            "after the parse"
        );
        Instant::now()
    });
    assert!(
        read.commands
            .is_some_and(|commands| commands.report.is_at_prompt())
    );

    let read = reader.read(b"text", terminal, || panic!("the read holds no mark"));
    assert_eq!(read.commands, None);
}

#[test]
fn a_bell_and_a_notification_in_one_read_leave_no_bell_for_the_next_read() {
    let mut terminal = Terminal::of_the_shell_host();
    assert!(terminal.read(b"\x1b]9;Done\x07\x07").attention);
    assert!(!terminal.read(b"text").attention);
}

#[test]
fn a_sequence_split_across_two_reads_is_found_wherever_the_split_falls() {
    let output: &[u8] =
        b"out\x1b]133;C\x07text\x1b]777;notify;Title;Body\x1b\\\x1b]133;D;1\x1b\\$ ";
    let window = WindowFound {
        exit_statuses: vec![ExitStatus::Failed(1)],
        starts: 1,
        notifications: vec![text("Title", "Body")],
    };
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(window_finds(&[first, second]), window, "split at {split}");
    }
    let output: &[u8] = b"text\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]9;Done\x07";
    let shell_host = ShellHostFound {
        attention: 1,
        folders: vec![PathBuf::from("C:\\Users\\jan")],
    };
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            shell_host_finds(&[first, second]),
            shell_host,
            "split at {split}"
        );
    }
}

#[test]
fn a_sequence_ends_at_a_bell_or_at_a_string_terminator() {
    assert_eq!(
        window_finds(&[
            b"\x1b]133;D;2\x07",
            b"\x1b]133;D;3\x1b\\",
            b"\x1b]9;bell\x07",
            b"\x1b]9;string terminator\x1b\\",
        ]),
        WindowFound {
            exit_statuses: vec![ExitStatus::Failed(2), ExitStatus::Failed(3)],
            starts: 0,
            notifications: vec![text("", "bell"), text("", "string terminator")],
        }
    );
    assert_eq!(
        shell_host_finds(&[b"\x1b]7;file:///a\x07", b"\x1b]7;file:///b\x1b\\"]).folders,
        [PathBuf::from("/a"), PathBuf::from("/b")]
    );
}

#[test]
fn a_read_with_two_notifications_gives_the_first_and_one_with_two_folders_the_last() {
    assert_eq!(
        window_finds(&[b"\x1b]9;first\x07\x1b]9;second\x07"]).notifications,
        [text("", "first")]
    );
    assert_eq!(
        shell_host_finds(&[b"\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]7;file:///tmp/a%20b\x07$ "])
            .folders,
        [PathBuf::from("/tmp/a b")]
    );
}

/// An OSC 99 part that comes after the read's first notification still waits for the rest.
#[test]
fn a_notification_whose_first_part_follows_another_one_in_its_read_is_found_in_a_later_read() {
    let reads: [&[u8]; 2] = [
        b"\x1b]9;first\x07\x1b]99;i=1:d=0:p=title;Claude Code\x1b\\",
        b"\x1b]99;i=1:d=1:p=body;Waiting\x1b\\",
    ];
    assert_eq!(
        window_finds(&reads).notifications,
        [text("", "first"), text("Claude Code", "Waiting")]
    );
    assert_eq!(shell_host_finds(&reads).attention, 2);
}

#[test]
fn a_sequence_that_an_escape_cuts_off_gives_nothing_and_the_next_one_is_found() {
    assert_eq!(
        shell_host_finds(&[b"\x1b]9;9;C:\\cut\x1b[0m\x1b]9;9;C:\\cut\x1b]9;9;D:\\work\x07"])
            .folders,
        [PathBuf::from("D:\\work")]
    );
}

#[test]
fn a_sequence_longer_than_the_framing_keeps_is_found_as_its_kind_says_and_the_next_one_too() {
    let long_mark = format!("\x1b]133;D;1;{}\x07", "a".repeat(100_000));
    let long_notification = format!("\x1b]9;{}\x1b\\", "b".repeat(100_000));
    assert_eq!(
        window_finds(&[
            long_mark.as_bytes(),
            b"\x1b]133;D;2\x07",
            long_notification.as_bytes(),
            b"\x1b]9;next\x07",
        ]),
        WindowFound {
            exit_statuses: vec![ExitStatus::Failed(2)],
            starts: 0,
            notifications: vec![text("", &"b".repeat(1000)), text("", "next")],
        }
    );
    let long_folder = format!("\x1b]9;9;C:\\{}\x07", "a".repeat(100_000));
    assert_eq!(
        shell_host_finds(&[long_folder.as_bytes(), b"\x1b]9;9;C:\\short\x07"]).folders,
        [PathBuf::from("C:\\short")]
    );
}

#[test]
fn text_that_looks_like_a_sequence_without_its_escape_gives_nothing() {
    let text: &[u8] = b"133;D;1 ] 9;text \x1b[1mbold ] 9;9;C:\\ 7;file:///tmp";
    assert_eq!(window_finds(&[text]), WindowFound::default());
    assert_eq!(shell_host_finds(&[text]), ShellHostFound::default());
}

mod generated;
mod resize;
