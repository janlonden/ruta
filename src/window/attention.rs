//! The bell, the attention mark and the OS notification, from `docs/design.md`, sections
//! "Titles and marks" and "Notifications". This module is in the shell. The arrangement decides
//! the mark, and this module reads the window's activation and posts the notification. A
//! change of the arrangement removes it.

use std::path::Path;

use gpui::{App, Context, SystemNotification, SystemNotificationResponse, Window, WindowId};

use super::{RutaWindow, home_folder};
use crate::arrangement::Arrangement;
use crate::command::Platform;
use crate::grid::TerminalId;
use crate::notification_sequence::NotificationText;
use crate::sidebar;

/// The bundle identifier of `Ruta.app`, from `macos/Info.plist`. macOS ties the permission to
/// post notifications to it.
const APP_IDENTIFIER: &str = "io.github.janlonden.ruta";

/// Gives the app the name that its notifications show, and makes a click on a notification
/// focus the terminal that posted it. The app calls this once, before it opens a window.
pub(crate) fn start_notifications(cx: &mut App) {
    cx.set_app_identity(APP_IDENTIFIER, crate::APP_NAME);
    if cfg!(target_os = "macos") && !runs_from_app_bundle() {
        eprintln!(
            "ruta: notifications are off, because macOS posts them only for an app bundle. \
             macos/README.md says how to build Ruta.app."
        );
    }
    cx.on_system_notification_response(|response, cx| answer_click(&response, cx));
}

/// Whether the binary sits in an app bundle, as `macos/bundle.sh` puts it in
/// `Ruta.app/Contents/MacOS`. GPUI checks this too and posts nothing outside a bundle, but it
/// only says so in a log that Ruta doesn't show.
fn runs_from_app_bundle() -> bool {
    std::env::current_exe().is_ok_and(|binary| {
        binary
            .parent()
            .is_some_and(|folder| folder.ends_with(Path::new("Contents/MacOS")))
    })
}

/// The tag of the notification of terminal `id` in the window `window_id`. A terminal's id is
/// unique only within its window, so the tag names both.
fn tag(window_id: WindowId, id: TerminalId) -> String {
    format!("{}-{}", window_id.as_u64(), id.0)
}

/// The window and the terminal that `tag` names, if it is a tag that `tag` wrote.
fn parse_tag(tag: &str) -> Option<(WindowId, TerminalId)> {
    let (window_id, id) = tag.split_once('-')?;
    Some((
        WindowId::from(window_id.parse::<u64>().ok()?),
        TerminalId(id.parse().ok()?),
    ))
}

/// Answers a click on a notification: the terminal's window comes to the front with the
/// terminal focused. When the terminal or its window is gone, only the app comes to the front.
fn answer_click(response: &SystemNotificationResponse, cx: &mut App) {
    cx.activate(true);
    let Some((window_id, id)) = parse_tag(&response.tag) else {
        return;
    };
    let window = cx
        .windows()
        .into_iter()
        .filter(|window| window.window_id() == window_id)
        .find_map(|window| window.downcast::<RutaWindow>());
    let Some(window) = window else {
        return;
    };
    // The update fails only when the window closed after the lookup.
    window
        .update(cx, |this, window, cx| this.show_terminal(id, window, cx))
        .ok();
}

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
        cx.show_system_notification(SystemNotification {
            tag: tag(window.window_handle().window_id(), id).into(),
            title: shown.title.into(),
            body: shown.body.into(),
            actions: Vec::new(),
        });
        window.request_attention();
    }

    /// Clears the attention mark of the focused terminal while the window is active. The
    /// change removes its notification.
    pub(super) fn see_focused(&mut self, window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            self.change_arrangement(Arrangement::see_focused, window, cx);
        }
    }

    /// Removes the notifications of the terminals that have the attention mark.
    pub(super) fn dismiss_all(&self, window_id: WindowId, cx: &App) {
        for id in self.arrangement.with_attention() {
            dismiss(window_id, id, cx);
        }
    }

    /// Brings the window to the front with terminal `id` focused, restored first when it is
    /// minimized. Does nothing when the terminal is gone, and the app alone comes to the front.
    fn show_terminal(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.terminals.contains_key(&id) {
            return;
        }
        window.activate_window();
        // The terminal takes the keyboard, so a box over the grid and the preview close first
        // and leave nothing drawn over the grid without it.
        self.close_box(window, cx);
        self.close_preview(window, cx);
        if self.arrangement.minimized().contains(&id) {
            self.restore(id, window, cx);
        } else if self.change_arrangement(|arrangement| arrangement.focus(id), window, cx) {
            self.focus_terminal(window, cx);
        }
    }
}

/// Removes the notification of terminal `id` in the window `window_id`. The terminal may have
/// posted none, because its window was active when it rang, and then this does nothing.
pub(super) fn dismiss(window_id: WindowId, id: TerminalId, cx: &App) {
    // The task only says when the platform call returned, and nothing waits for that.
    cx.dismiss_system_notification(&tag(window_id, id)).detach();
}
