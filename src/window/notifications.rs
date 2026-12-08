//! The OS notifications of the attention mark and the ended mark, from `docs/design.md`,
//! section "Notifications": the app's identity, posting and removing them, and the click on
//! one. This module is in the shell. The arrangement decides the marks, and a change of the
//! arrangement removes their notifications.

use std::path::Path;

use gpui::{App, Context, SystemNotification, SystemNotificationResponse, Window, WindowId};

use super::RutaWindow;
use crate::grid::TerminalId;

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

/// The mark that a terminal's notification belongs to. The ended mark and the attention mark
/// clear at different times, so a terminal may have one notification of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotifyingMark {
    Attention,
    Ended,
}

/// The end of the tag of an ended mark's notification.
const ENDED_TAG_END: &str = "-ended";

/// The tag of the notification of `mark` of terminal `id` in the window `window_id`. A
/// terminal's id is unique only within its window, so the tag names both.
fn tag(window_id: WindowId, id: TerminalId, mark: NotifyingMark) -> String {
    let end = match mark {
        NotifyingMark::Attention => "",
        NotifyingMark::Ended => ENDED_TAG_END,
    };
    format!("{}-{}{end}", window_id.as_u64(), id.0)
}

/// The window and the terminal that `tag` names, if it is a tag that `tag` wrote.
fn parse_tag(tag: &str) -> Option<(WindowId, TerminalId)> {
    let tag = tag.strip_suffix(ENDED_TAG_END).unwrap_or(tag);
    let (window_id, id) = tag.split_once('-')?;
    Some((
        WindowId::from(window_id.parse::<u64>().ok()?),
        TerminalId(id.parse().ok()?),
    ))
}

/// Posts the notification of `mark` of terminal `id` in the window `window_id`. It replaces
/// the terminal's last one of the same mark.
pub(super) fn post(
    window_id: WindowId,
    id: TerminalId,
    mark: NotifyingMark,
    title: String,
    body: String,
    cx: &App,
) {
    cx.show_system_notification(SystemNotification {
        tag: tag(window_id, id, mark).into(),
        title: title.into(),
        body: body.into(),
        actions: Vec::new(),
    });
}

/// Removes the notification of `mark` of terminal `id` in the window `window_id`. The terminal
/// may have posted none, such as for a bell while its window was active, and then this does
/// nothing.
pub(super) fn dismiss(window_id: WindowId, id: TerminalId, mark: NotifyingMark, cx: &App) {
    // The task only says when the platform call returned, and nothing waits for that.
    cx.dismiss_system_notification(&tag(window_id, id, mark))
        .detach();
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
    /// Removes the notifications of the terminals that have the attention mark or the ended
    /// mark.
    pub(super) fn dismiss_all(&self, window_id: WindowId, cx: &App) {
        for id in self.arrangement.with_attention() {
            dismiss(window_id, id, NotifyingMark::Attention, cx);
        }
        for id in self.arrangement.with_ended_notification() {
            dismiss(window_id, id, NotifyingMark::Ended, cx);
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
