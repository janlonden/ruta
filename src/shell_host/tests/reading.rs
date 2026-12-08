//! What a window and the shell host each make of one read of a shell's output, for each kind of
//! sequence that the output can hold, and what the shell host sends on to its window.

use super::super::parsed::{Delivery, ParsedTerminal};
use super::*;
use crate::images;
use crate::locking::lock;
use crate::notification_sequence::NotificationText;
use crate::pty::{Event, FeedEvent};
use crate::shell_integration::{ExitStatus, FolderScanner};

/// What a window makes of a read.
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

fn window_reads(bytes: &[u8]) -> Window {
    let (feed, mut events) = Feed::new(SIZE, SCROLLBACK);
    let mut feed = feed;
    feed.advance(bytes);
    let mut window = Window {
        exit_status: feed
            .reported_commands()
            .get()
            .last_ended()
            .map(|ended| ended.exit_status),
        images: lock(&feed.images()).count(),
        waits: feed.sync_deadline().is_some(),
        ..Window::default()
    };
    for event in std::iter::from_fn(|| events.try_recv().ok()) {
        match event {
            FeedEvent::Terminal(Event::PtyWrite(reply)) => window.replies.push(reply),
            FeedEvent::Terminal(Event::Bell) => window.bell = true,
            FeedEvent::Terminal(Event::Wakeup) => window.shown = true,
            FeedEvent::Terminal(_) => {}
            FeedEvent::Notification(text) => window.notification = Some(text),
        }
    }
    window
}

fn shell_host_reads(bytes: &[u8]) -> ShellHost {
    let mut terminal = ParsedTerminal::new(SIZE, SCROLLBACK);
    let parsed = terminal.advance(bytes, Delivery::Kept);
    let forward = if *parsed.forward == *bytes {
        Forward::AsRead
    } else {
        Forward::Changed
    };
    let waits = parsed.deadline.is_some();
    ShellHost {
        folder: FolderScanner::default().scan(bytes),
        forward,
        images: terminal.image_count(),
        waits,
        attention: terminal.take_replay().bell,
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
        assert_eq!(window_reads(&bytes), window, "the window, for {kind}");
        assert_eq!(
            shell_host_reads(&bytes),
            shell_host,
            "the shell host, for {kind}"
        );
    }
}
