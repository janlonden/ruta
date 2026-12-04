//! The thread of a window's connection that reads the shell host's messages: it feeds each
//! shell's output into its terminal, replays a shell that a request attaches, and hands the
//! answers to the request that waits. This module is in the edge layer.

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use super::super::feed::Feed;
use super::super::protocol::{RequestId, ToHost, ToWindow};
use super::super::{Frames, Stream};
use super::{Feeds, Recipients, send};
use crate::locking::lock;

/// Reads the shell host's messages until the connection closes, and then ends every terminal.
pub(super) fn read(mut stream: Stream, mut frames: Frames, feeds: &Feeds, recipients: &Recipients) {
    loop {
        // A synchronized update that times out shows what it held, so the read waits no
        // longer than the first one's deadline.
        let deadline = lock(&feeds.by_shell)
            .values()
            .filter_map(Feed::sync_deadline)
            .min();
        let wait = deadline.map(|deadline| {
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
                let now = Instant::now();
                lock(&feeds.by_shell)
                    .values_mut()
                    .filter(|feed| feed.sync_deadline().is_some_and(|deadline| deadline <= now))
                    .for_each(Feed::end_sync);
            }
            _ => break,
        }
    }
    for (_, feed) in lock(&feeds.by_shell).drain() {
        feed.exit();
    }
}

/// Feeds output to its terminal, closes the terminal of a shell that ended, replays a shell
/// that a request attaches, and hands answers to the request that waits. A shell that an
/// answer opens or attaches after its request stopped waiting has no terminal, so the reader
/// ends a shell that opened and leaves an attached one running for a later window.
fn handle(message: ToWindow, feeds: &Feeds, recipients: &Recipients) {
    match message {
        ToWindow::Output { shell, bytes } => {
            if let Some(feed) = lock(&feeds.by_shell).get_mut(&shell) {
                feed.advance(&bytes);
            }
        }
        ToWindow::Ended { shell } => {
            // alacritty's `EventLoop` sends `Exit` after the last output, and so does this.
            if let Some(feed) = lock(&feeds.by_shell).remove(&shell) {
                feed.exit();
            }
        }
        ToWindow::Opened { request, shell, .. } => {
            match waiting_for(request, feeds) {
                Some(feed) => {
                    lock(&feeds.by_shell).insert(shell, feed);
                }
                None => send(&recipients.writer, &ToHost::End { shell }),
            }
            answer(message, recipients);
        }
        ToWindow::Folder { shell, folder } => {
            if let Some(feed) = lock(&feeds.by_shell).get(&shell) {
                feed.set_folder(folder);
            }
        }
        // The replay goes into the terminal before the feed takes the shell's later output,
        // which the shell host sends after it.
        ToWindow::Replay {
            request,
            shell,
            ref bytes,
            unreceived,
            ref folder,
        } => {
            match waiting_for(request, feeds) {
                Some(mut feed) => {
                    feed.replay(bytes, unreceived);
                    if let Some(folder) = folder {
                        feed.set_folder(folder.clone());
                    }
                    lock(&feeds.by_shell).insert(shell, feed);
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

/// The feed that waits for the answer to `request`, or `None` when the request stopped
/// waiting before the answer came.
fn waiting_for(request: RequestId, feeds: &Feeds) -> Option<Feed> {
    let mut waiting = lock(&feeds.waiting);
    match waiting.take() {
        Some((waits, feed)) if waits == request => Some(feed),
        other => {
            *waiting = other;
            None
        }
    }
}

fn answer(message: ToWindow, recipients: &Recipients) {
    // The send fails only once the connection is dropped, and then no request waits.
    let _ = recipients.answers.send(message);
}
