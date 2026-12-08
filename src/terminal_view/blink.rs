//! The blink of a terminal's cursor: 530 milliseconds shown and 530 hidden, started over in the
//! shown phase by each key and each output that moves the cursor (`docs/design.md`, Terminal
//! features). This module is in the shell.

use alacritty_terminal::index::Point;
use gpui::{Context, Task, Window};

use super::TerminalView;
use crate::{cursor, look, settings};

/// The blink of the cursor of the terminal with the keyboard, while its cursor blinks. Its timer
/// runs only while it exists.
pub(super) struct Blink {
    /// Whether the cursor is in its hidden phase.
    hidden: bool,
    /// The cursor's place when the blink started, so output that moves the cursor starts it over.
    point: Point,
    _timer: Task<()>,
}

impl Blink {
    fn start(point: Point, cx: &mut Context<TerminalView>) -> Blink {
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(look::CURSOR_BLINK).await;
                // The update fails only once the terminal is gone, and then nothing blinks.
                let updated = this.update(cx, |this, cx| {
                    if let Some(blink) = &mut this.blink {
                        blink.hidden = !blink.hidden;
                    }
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        Blink {
            hidden: false,
            point,
            _timer: timer,
        }
    }
}

impl TerminalView {
    /// Starts the blink when the terminal has the keyboard and its cursor blinks, and stops it
    /// otherwise. Each render calls it, so a change of the focus, of the config file or of a
    /// program's cursor reaches it.
    pub(super) fn follow_blink(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (style, point) = {
            let term = self.pty.term().lock();
            (term.cursor_style(), term.grid().cursor.point)
        };
        let focused = self.focus_handle.is_focused(window);
        let blinks = cursor::blinks(focused, style, settings::config(cx).cursor);
        match (blinks, self.blink.is_some()) {
            (true, false) => self.blink = Some(Blink::start(point, cx)),
            (false, true) => self.blink = None,
            (true, true) | (false, false) => {}
        }
    }

    /// Starts the blink over in its shown phase at the next render, as a key does.
    pub(super) fn restart_blink(&mut self) {
        self.blink = None;
    }

    /// Starts the blink over when output moved the cursor.
    pub(super) fn restart_blink_after_output(&mut self) {
        let point = self.pty.term().lock().grid().cursor.point;
        if self
            .blink
            .as_ref()
            .is_some_and(|blink| blink.point != point)
        {
            self.restart_blink();
        }
    }

    /// Whether the blink hides the cursor now.
    pub(super) fn is_blinked_off(&self) -> bool {
        self.blink.as_ref().is_some_and(|blink| blink.hidden)
    }
}
