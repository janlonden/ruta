//! The bell and the attention mark, from `docs/design.md`, sections "Titles and marks" and
//! "Notifications". This module is in the shell. The arrangement decides the mark, and this
//! module reads the window's activation and posts the mark's notification.

use gpui::{Context, Window};

use super::notifications::{self, NotifyingMark};
use super::{RutaWindow, home_folder};
use crate::command::Platform;
use crate::grid::TerminalId;
use crate::notification_sequence::NotificationText;
use crate::sidebar;

impl RutaWindow {
    /// Takes a bell from terminal `id`, or a notification sequence with its `text`.
    /// `Arrangement::ring` decides whether it gets the attention mark and posts a
    /// notification, and a notification also asks for the window's attention.
    pub(super) fn ring(
        &mut self,
        id: TerminalId,
        text: Option<&NotificationText>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rung) = self.arrangement.ring(id, window.is_window_active()) else {
            return;
        };
        self.set_arrangement(rung.arrangement, window, cx);
        if !rung.notifies {
            return;
        }
        let title = self.status(id).map(|status| status.title().to_string());
        let folder = self
            .terminal(id)
            .and_then(|view| view.read(cx).pty().folder())
            .map_or_default(|folder| {
                sidebar::folder_label(&folder, &home_folder(), Platform::current())
            });
        let shown = text
            .cloned()
            .unwrap_or_default()
            .or_terminal(&title.unwrap_or_default(), &folder);
        notifications::post(
            window.window_handle().window_id(),
            id,
            NotifyingMark::Attention,
            shown.title,
            shown.body,
            cx,
        );
        window.request_attention();
    }

    /// Clears the attention mark and the ended mark of the focused terminal while the window
    /// is active. The change removes their notifications.
    pub(super) fn see_focused(&mut self, window: &Window, cx: &mut Context<Self>) {
        let window_active = window.is_window_active();
        self.change_arrangement(
            |arrangement| arrangement.see_focused(window_active),
            window,
            cx,
        );
    }
}
