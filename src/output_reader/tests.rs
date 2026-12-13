//! What a window and the shell host each make of one read of a shell's output, for each kind of
//! sequence that the output can hold, what the shell host sends on to its window, and how the
//! framing finds the sequences across reads.

use std::cell::Cell;
use std::rc::Rc;

use alacritty_terminal::event::Event;

use super::*;
use crate::images::{self, ReadFile};
use crate::shell_integration::{CommandMark, CommandReport, ExitStatus};
use crate::testing;

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

const SCROLLBACK: usize = crate::config::SCROLLBACK_LINES;

/// What a window makes of a read.
#[derive(Debug, Default, PartialEq)]
struct Window {
    /// The replies to the program.
    replies: Vec<String>,
    bell: bool,
    notification: Option<Notification>,
    /// The exit status of the last command that ended.
    exit_status: Option<ExitStatus>,
    images: usize,
    /// Whether the view is asked to draw.
    shown: bool,
    /// Whether a synchronized update waits for its end.
    waits: bool,
}

/// What the shell host makes of a read that no window received.
#[derive(Debug, Default, PartialEq)]
struct ShellHost {
    /// Whether the next window that connects sets the attention mark.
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

/// What a new terminal, its images that read files with `read_file`, and `reader` make of
/// `bytes`, and whether the terminal's bell rang.
fn read_in<T>(
    mut reader: OutputReader,
    read_file: ReadFile,
    bytes: &[u8],
    summary: impl FnOnce(Pass, &Images, &OutputReader, bool) -> T,
) -> T {
    let bells = Bells::default();
    let mut term = new_term(SIZE, SCROLLBACK, bells.clone());
    let mut images = Images::new(SIZE, read_file);
    let pass = reader.read(&mut term, &mut images, bytes);
    summary(pass, &images, &reader, bells.0.get())
}

fn window_reads(bytes: &[u8]) -> Window {
    read_in(
        OutputReader::window(),
        images::no_files,
        bytes,
        |Pass { parsed, framed }, images, reader, bell| {
            assert_eq!(parsed.forward, None, "the window sends nothing on");
            assert_eq!(framed.folder, None, "the window finds no folder");
            let report = framed
                .marks
                .iter()
                .fold(CommandReport::default(), |report, &mark| {
                    report.after(mark, Instant::now())
                });
            Window {
                replies: parsed.replies,
                bell,
                notification: framed.notification,
                exit_status: report.last_ended().map(|ended| ended.exit_status),
                images: images.count(),
                shown: parsed.shown,
                waits: reader.sync_deadline().is_some(),
            }
        },
    )
}

fn shell_host_reads(bytes: &[u8]) -> ShellHost {
    read_in(
        OutputReader::shell_host(),
        images::file::read,
        bytes,
        |Pass { parsed, framed }, images, reader, bell| {
            assert_eq!(
                parsed.replies,
                Vec::<String>::new(),
                "the shell host answers nothing"
            );
            assert_eq!(framed.marks, [], "the shell host finds no marks");
            let forward = match parsed.forward {
                Some(forward) if *forward == *bytes => Forward::AsRead,
                Some(_) => Forward::Changed,
                None => panic!("the shell host sends every read on"),
            };
            ShellHost {
                attention: bell || framed.notification == Some(Notification::AsBell),
                folder: framed.folder,
                forward,
                images: images.count(),
                waits: reader.sync_deadline().is_some(),
            }
        },
    )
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
                notification: Some(Notification::Text(text("", "Done"))),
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
                notification: Some(Notification::Text(text("Claude Code", "Waiting"))),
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
                notification: Some(Notification::Text(text("Claude Code", ""))),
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
        assert_eq!(window_reads(&bytes), window, "the window, for {kind}");
        assert_eq!(
            shell_host_reads(&bytes),
            shell_host,
            "the shell host, for {kind}"
        );
    }
}

/// What a reader framed in reads taken in order.
#[derive(Debug, Default, PartialEq)]
struct Framed {
    marks: Vec<CommandMark>,
    notifications: Vec<Notification>,
    folders: Vec<PathBuf>,
}

fn framed(mut reader: OutputReader, reads: &[&[u8]]) -> Framed {
    reads
        .iter()
        .map(|read| reader.frame(read))
        .fold(Framed::default(), |all, read| Framed {
            marks: [all.marks, read.marks].concat(),
            notifications: all
                .notifications
                .into_iter()
                .chain(read.notification)
                .collect(),
            folders: all.folders.into_iter().chain(read.folder).collect(),
        })
}

fn window_frames(reads: &[&[u8]]) -> Framed {
    framed(OutputReader::window(), reads)
}

fn shell_host_frames(reads: &[&[u8]]) -> Framed {
    framed(OutputReader::shell_host(), reads)
}

fn notified(title: &str, body: &str) -> Notification {
    Notification::Text(text(title, body))
}

#[test]
fn a_sequence_split_across_two_reads_is_found_wherever_the_split_falls() {
    let output: &[u8] =
        b"out\x1b]133;C\x07text\x1b]777;notify;Title;Body\x1b\\\x1b]133;D;1\x1b\\$ ";
    let window = Framed {
        marks: vec![
            CommandMark::CommandStart,
            CommandMark::CommandEnd(ExitStatus::Failed(1)),
        ],
        notifications: vec![notified("Title", "Body")],
        ..Framed::default()
    };
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(window_frames(&[first, second]), window, "split at {split}");
    }
    let output: &[u8] = b"text\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]9;Done\x07";
    let shell_host = Framed {
        notifications: vec![Notification::AsBell],
        folders: vec![PathBuf::from("C:\\Users\\jan")],
        ..Framed::default()
    };
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            shell_host_frames(&[first, second]),
            shell_host,
            "split at {split}"
        );
    }
}

#[test]
fn a_sequence_ends_at_a_bell_or_at_a_string_terminator() {
    assert_eq!(
        window_frames(&[
            b"\x1b]133;D;2\x07\x1b]133;D;3\x1b\\",
            b"\x1b]9;bell\x07",
            b"\x1b]9;string terminator\x1b\\",
        ]),
        Framed {
            marks: vec![
                CommandMark::CommandEnd(ExitStatus::Failed(2)),
                CommandMark::CommandEnd(ExitStatus::Failed(3)),
            ],
            notifications: vec![notified("", "bell"), notified("", "string terminator")],
            ..Framed::default()
        }
    );
    assert_eq!(
        shell_host_frames(&[b"\x1b]7;file:///a\x07", b"\x1b]7;file:///b\x1b\\"]).folders,
        [PathBuf::from("/a"), PathBuf::from("/b")]
    );
}

#[test]
fn a_read_with_two_notifications_gives_the_first_and_one_with_two_folders_the_last() {
    assert_eq!(
        window_frames(&[b"\x1b]9;first\x07\x1b]9;second\x07"]).notifications,
        [notified("", "first")]
    );
    assert_eq!(
        shell_host_frames(&[
            b"\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]7;file:///tmp/a%20b\x07$ "
        ])
        .folders,
        [PathBuf::from("/tmp/a b")]
    );
}

#[test]
fn a_sequence_that_an_escape_cuts_off_gives_nothing_and_the_next_one_is_found() {
    assert_eq!(
        shell_host_frames(&[b"\x1b]9;9;C:\\cut\x1b[0m\x1b]9;9;C:\\cut\x1b]9;9;D:\\work\x07"])
            .folders,
        [PathBuf::from("D:\\work")]
    );
}

#[test]
fn a_sequence_longer_than_the_framing_keeps_is_found_as_its_kind_says_and_the_next_one_too() {
    let long_mark = format!("\x1b]133;D;1;{}\x07", "a".repeat(100_000));
    let long_notification = format!("\x1b]9;{}\x1b\\", "b".repeat(100_000));
    assert_eq!(
        window_frames(&[
            long_mark.as_bytes(),
            b"\x1b]133;D;2\x07",
            long_notification.as_bytes(),
            b"\x1b]9;next\x07",
        ]),
        Framed {
            marks: vec![CommandMark::CommandEnd(ExitStatus::Failed(2))],
            notifications: vec![notified("", &"b".repeat(1000)), notified("", "next")],
            ..Framed::default()
        }
    );
    let long_folder = format!("\x1b]9;9;C:\\{}\x07", "a".repeat(100_000));
    assert_eq!(
        shell_host_frames(&[long_folder.as_bytes(), b"\x1b]9;9;C:\\short\x07"]).folders,
        [PathBuf::from("C:\\short")]
    );
}

#[test]
fn text_that_looks_like_a_sequence_without_its_escape_gives_nothing() {
    let text: &[u8] = b"133;D;1 ] 9;text \x1b[1mbold ] 9;9;C:\\ 7;file:///tmp";
    assert_eq!(window_frames(&[text]), Framed::default());
    assert_eq!(shell_host_frames(&[text]), Framed::default());
}

mod generated;
mod resize;
