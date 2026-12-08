//! The thread of a window's connection that reads the shell host's messages: it feeds each
//! shell's output into the window's terminal of the shell, rebuilds the terminal of a shell
//! that a request attaches, and hands the answers to the request that waits. This module is in
//! the edge layer.

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use super::super::protocol::{ToHost, ToWindow};
use super::super::{Frames, Stream};
use super::{Feeds, Recipients, send};

/// Reads the shell host's messages until the connection closes, and then ends every terminal.
pub(super) fn read(mut stream: Stream, mut frames: Frames, feeds: &Feeds, recipients: &Recipients) {
    loop {
        // A synchronized update that times out shows what it held, so the read waits no
        // longer than the first one's deadline.
        let wait = feeds.sync_deadline().map(|deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1))
        });
        if stream.set_read_timeout(wait).is_err() {
            break;
        }
        let mut valid = true;
        let read = frames.read(&mut stream, |body| match ToWindow::decode(body) {
            Some(message) => handle(message, feeds, recipients),
            None => valid = false,
        });
        match read {
            Ok(true) if valid => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                feeds.end_syncs_due(Instant::now());
            }
            _ => break,
        }
    }
    for feed in feeds.remove_all() {
        feed.exit();
    }
}

/// Feeds output to its terminal, closes the terminal of a shell that ended, rebuilds the
/// terminal of a shell that a request attaches, and hands answers to the request that waits.
/// A shell that an answer opens or attaches after its request stopped waiting has no terminal,
/// so the reader ends a shell that opened and leaves an attached one running for a later
/// window.
fn handle(message: ToWindow, feeds: &Feeds, recipients: &Recipients) {
    match message {
        ToWindow::Output { shell, bytes } => {
            feeds.advance(shell, &bytes);
        }
        ToWindow::Ended { shell } => {
            // alacritty's `EventLoop` sends `Exit` after the last output, and so does this.
            if let Some(feed) = feeds.remove(shell) {
                feed.exit();
            }
        }
        ToWindow::Opened { request, shell, .. } => {
            match feeds.waiting_for(request) {
                Some(feed) => feeds.insert(shell, feed),
                None => send(&recipients.writer, &ToHost::End { shell }),
            }
            answer(message, recipients);
        }
        ToWindow::Folder { shell, folder } => {
            feeds.set_folder(shell, folder);
        }
        // The state goes into the terminal before the feed takes the rest of a long state and
        // the shell's later output, which the shell host sends after it.
        ToWindow::Replay {
            request,
            shell,
            ref bytes,
            bell,
            ref folder,
        } => {
            match feeds.waiting_for(request) {
                Some(mut feed) => {
                    feed.replay(bytes, bell);
                    if let Some(folder) = folder {
                        feed.set_folder(folder.clone());
                    }
                    feeds.insert(shell, feed);
                }
                None => send(&recipients.writer, &ToHost::Detach { shell }),
            }
            answer(message, recipients);
        }
        // The send fails only once the connection is dropped, and then no app takes the ask.
        ToWindow::OpenWindow => {
            let _ = recipients.window_requests.unbounded_send(());
        }
        ToWindow::Hello { .. }
        | ToWindow::NotOpened { .. }
        | ToWindow::NotAttached { .. }
        | ToWindow::Shells { .. }
        | ToWindow::HandedOver { .. } => {
            answer(message, recipients);
        }
    }
}

fn answer(message: ToWindow, recipients: &Recipients) {
    // The send fails only once the connection is dropped, and then no request waits.
    let _ = recipients.answers.send(message);
}
