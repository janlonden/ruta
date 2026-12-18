//! Saving the windows to the state file: after each change once a pause passes, and at once
//! for a quit or a restart, after which nothing saves again. `docs/design.md`, section
//! "Windows and quitting", has the rules. This module is in the shell.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, Global, Task};

use super::{Closed, ruta_windows};
use crate::ending::Save;
use crate::saved::{Saved, SavedWindow, Writer};
use crate::settings;
use crate::shell_host_connection::host_id;

/// How long the app waits after a change before it saves the windows, so a drag that moves a
/// window doesn't write on every frame (`docs/design.md`, "Windows and quitting").
pub(super) const SAVE_PAUSE: Duration = Duration::from_millis(500);

/// The saving of the windows to the state file. The app has it once `start_with` was given a
/// state file, so a test that opens a window on its own saves nothing.
struct Saving {
    writer: Writer,
    /// The number of the last save that took the windows, which orders the writes.
    last_number: u64,
    /// The save that waits for the pause after the last change to end. Replacing it cancels
    /// it.
    waiting: Option<Task<()>>,
    /// The saved windows as the launch loaded them, which every save writes while the shell
    /// host speaks another protocol version (`docs/design.md`, Updates).
    loaded: Option<Saved>,
}

impl Global for Saving {}

/// Starts the saving of the windows to the state file at `path`. With `loaded`, every save
/// writes it instead of the windows.
pub(super) fn start_saving(path: PathBuf, loaded: Option<Saved>, cx: &mut App) {
    cx.set_global(Saving {
        writer: Writer::new(path),
        last_number: 0,
        waiting: None,
        loaded,
    });
}

/// A save of the windows as they were when it took them, with its number.
struct NumberedSave {
    writer: Writer,
    number: u64,
    saved: Saved,
}

impl NumberedSave {
    /// Writes the state file, and prints why when it can't, as the app has no window to show
    /// it in when it quits.
    fn write(&self) {
        if let Err(error) = self.writer.write(&self.saved, self.number) {
            eprintln!(
                "ruta: could not save the windows to {}: {error:#}",
                self.writer.path().display()
            );
        }
    }
}

/// Saves the windows off the main thread once `SAVE_PAUSE` passes without another change.
/// Each change of what a launch restores calls it: the arrangement, the windows, the sidebar
/// and the font size (`docs/design.md`, "Windows and quitting").
pub(crate) fn save_soon(cx: &mut App) {
    if !cx.has_global::<Saving>() {
        return;
    }
    let waiting = cx.spawn(async |cx| {
        cx.background_executor().timer(SAVE_PAUSE).await;
        let Some(save) = cx.update(|cx| take_windows(Save::WithShells, cx)) else {
            return;
        };
        cx.background_executor()
            .spawn(async move { save.write() })
            .await;
    });
    cx.global_mut::<Saving>().waiting = Some(waiting);
}

/// Saves the windows on the main thread as `save` says, for a quit or a restart, and cancels
/// the save that waits for the pause to end.
pub(super) fn save_now(save: Save, cx: &mut App) {
    if !cx.has_global::<Saving>() {
        return;
    }
    cx.global_mut::<Saving>().waiting = None;
    if let Some(save) = take_windows(save, cx) {
        save.write();
    }
}

/// Saves the windows on the main thread as `save` says, and stops every save after it, the
/// one of the quit included, so the app writes once at its end.
pub(super) fn save_for_the_last_time(save: Save, cx: &mut App) {
    save_now(save, cx);
    cx.remove_global::<Saving>();
}

/// The windows as `save` says a launch restores them, numbered after every save that took
/// them before, or `None` when the app saves nothing.
fn take_windows(save: Save, cx: &mut App) -> Option<NumberedSave> {
    let saving = cx.try_global::<Saving>()?;
    let saved = match (&saving.loaded, save) {
        (_, Save::Nothing) => return None,
        (Some(loaded), _) => loaded.clone(),
        (None, _) => windows_to_save(cx),
    };
    let saved = match save {
        Save::WithShells | Save::Nothing => saved,
        Save::WithoutShells => saved.without_shells(),
    };
    let saving = cx.global_mut::<Saving>();
    saving.last_number += 1;
    Some(NumberedSave {
        writer: saving.writer.clone(),
        number: saving.last_number,
        saved,
    })
}

/// The open windows, or the last window that closed when none is open, as a launch would
/// restore them.
fn windows_to_save(cx: &mut App) -> Saved {
    let mut windows: Vec<SavedWindow> = ruta_windows(cx)
        .into_iter()
        .filter_map(|handle| {
            handle
                .update(cx, |this, window, cx| this.saved(window, cx))
                .ok()
        })
        .collect();
    if windows.is_empty() {
        windows.extend(
            cx.try_global::<Closed>()
                .and_then(|closed| closed.0.clone()),
        );
    }
    Saved {
        windows,
        font_size_change: settings::font_size_change(cx),
        claude_notifications_declined: crate::claude_notifications::is_declined(cx),
        diff_form: settings::diff_form(cx),
        preview_place: settings::preview_place(cx),
        sidebar_width: settings::sidebar_width(cx),
        panel_width: settings::panel_width(cx),
        shell_host: host_id(cx),
        // A launch shows the welcome when the file has no record of it, so every save after
        // the launch records it as seen. The opening of the launch's first window starts a
        // save, so the record is in the file one `SAVE_PAUSE` after the welcome shows.
        welcome_seen: true,
    }
}
