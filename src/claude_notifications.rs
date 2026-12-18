//! Ruta's offer to turn on Claude Code's notifications in Ruta: where Claude Code's settings
//! file is, the reads and the write after "Turn on" off the main thread, and the question
//! (`docs/design.md`, Claude Code's notifications). This module is in the shell, and its
//! child `offer` decides. The state is a GPUI global, because the file belongs to the app and
//! not to a window.

use std::path::PathBuf;

use gpui::{App, AppContext, Global, PromptButton, PromptLevel, Window};

use crate::claude_settings::{self, file};
use crate::window::{Problems, home_folder};

pub(crate) mod offer;
// The tests run a copy of `/bin/sleep` in `/bin/sh`.
#[cfg(all(test, unix))]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use offer::{Answer, DETAIL, Offer, QUESTION};

/// Claude Code's settings file and what Ruta knows about the offer.
#[derive(Default)]
pub(crate) struct ClaudeNotifications {
    path: Option<PathBuf>,
    offer: Offer,
}

impl Global for ClaudeNotifications {}

/// Finds Claude Code's settings file from `CLAUDE_CONFIG_DIR` or the home folder and reads it.
pub(crate) fn start(cx: &mut App) {
    let config_dir = std::env::var_os(claude_settings::CONFIG_DIR);
    start_at(
        claude_settings::settings_path(config_dir.as_deref(), &home_folder()),
        cx,
    );
}

/// Reads the settings file at `path` off the main thread. The window tests call it with a file
/// in a scratch folder.
pub(crate) fn start_at(path: PathBuf, cx: &mut App) {
    cx.default_global::<ClaudeNotifications>().path = Some(path);
    read(std::convert::identity, cx);
}

/// Reads the settings file again once a terminal starts Claude Code, so a change made outside
/// Ruta counts, and then lets the toolbar show the Notifications button while the file offers
/// the hook.
/// The button waits for the read, so it doesn't show for a key set by hand since the last read.
pub(crate) fn claude_code_started(cx: &mut App) {
    read(Offer::claude_code_started, cx);
}

/// Reads the settings file again off the main thread, and then changes the offer with `then`.
fn read(then: fn(Offer) -> Offer, cx: &mut App) {
    let Some(path) = path(cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        let text = cx.background_spawn(async move { file::text(&path) }).await;
        let reading = text
            .map(|text| claude_settings::read(text.as_deref()))
            .map_err(|error| format!("{error:#}"));
        cx.update(|cx| change(|offer| then(offer.read(reading)), cx));
    })
    .detach();
}

/// Replaces the offer with what `changed` makes of it.
fn change(changed: impl FnOnce(Offer) -> Offer, cx: &mut App) {
    let notifications = cx.default_global::<ClaudeNotifications>();
    notifications.offer = changed(std::mem::take(&mut notifications.offer));
}

/// Claude Code's settings file, or `None` before `start`.
fn path(cx: &App) -> Option<PathBuf> {
    cx.try_global::<ClaudeNotifications>()?.path.clone()
}

/// Whether `question` holds for the offer. Before `start` nothing holds.
fn offer_is(question: impl FnOnce(&Offer) -> bool, cx: &App) -> bool {
    cx.try_global::<ClaudeNotifications>()
        .is_some_and(|notifications| question(&notifications.offer))
}

/// Whether the toolbar shows the Notifications button.
pub(crate) fn shows_button(cx: &App) -> bool {
    offer_is(Offer::shows_button, cx)
}

/// Whether the palette offers to turn on Claude Code's notifications.
pub(crate) fn is_offered(cx: &App) -> bool {
    offer_is(Offer::is_offered, cx)
}

/// Whether the user answered "Not now", as the state file keeps it.
pub(crate) fn is_declined(cx: &App) -> bool {
    offer_is(Offer::is_declined, cx)
}

/// Takes the answer "Not now" from the state file.
pub(crate) fn set_declined(declined: bool, cx: &mut App) {
    change(|offer| offer.declined(declined), cx);
}

/// What the problems box shows about Claude Code's settings file, under a heading that names
/// it, or `None` when nothing went wrong.
pub(crate) fn problems(cx: &App) -> Option<Problems> {
    let notifications = cx.try_global::<ClaudeNotifications>()?;
    let line = notifications.offer.problem()?;
    Some(Problems {
        heading: offer::problem_heading(notifications.path.as_deref()?).into(),
        lines: vec![line.to_string().into()],
    })
}

/// The question's answers as the dialog's buttons. macOS and Windows give Esc only to a cancel
/// button, and GPUI makes one from a text only when the text is "Cancel".
fn buttons() -> [PromptButton; 2] {
    Answer::ALL.map(|answer| {
        if answer.is_cancel() {
            PromptButton::cancel(answer.label())
        } else {
            PromptButton::new(answer.label())
        }
    })
}

/// Asks the question, and after "Turn on" adds Ruta's hook to the file off the main thread.
/// "Not now" hides the Notifications button for good, and the state file keeps it from the next
/// save.
pub(crate) fn ask(window: &mut Window, cx: &mut App) {
    let Some(path) = path(cx) else {
        return;
    };
    let answer = window.prompt(PromptLevel::Info, QUESTION, Some(DETAIL), &buttons(), cx);
    cx.spawn(async move |cx| {
        // An error is a prompt that went away without an answer, as when its window closed.
        match answer.await.ok().and_then(Answer::at) {
            Some(Answer::TurnOn) => {}
            Some(Answer::NotNow) => {
                cx.update(|cx| {
                    set_declined(true, cx);
                    crate::windows::save_soon(cx);
                });
                return;
            }
            None => return,
        }
        let written = cx
            .background_spawn(async move { file::turn_on(&path) })
            .await
            .map_err(|error| format!("{error:#}"));
        cx.update(|cx| change(|offer| offer.written(written), cx));
    })
    .detach();
}
