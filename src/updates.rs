//! The Update that the app has found, the checks that look for one at launch and then once a
//! day, and the watch of the program file that offers a restart after an install
//! (`docs/design.md`, Updates). This module is in the shell. The state is a GPUI global,
//! because the checks and the watch belong to the app and not to a window.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Context;
use gpui::{App, AppContext, Global, Task};

use crate::settings::{self, Settings};
use crate::update::{self, Build, Offer, Reload, Update};

/// How long the app waits between two reads of the wall clock, which say whether the next
/// check is due. GPUI's timer runs on a clock that stops while the computer sleeps: on macOS
/// `dispatch_after` with `DISPATCH_TIME_NOW`, which counts `mach_absolute_time`, and on Linux
/// `Instant`. A timer of 24 hours would wait 24 hours of waking time.
const CLOCK_READ_INTERVAL: Duration = Duration::from_hours(1);

/// How long the app waits between two reads of the program file.
const WATCH_INTERVAL: Duration = Duration::from_secs(2);

/// The Update the last check found, the checks while they run, and the program file once an
/// install changed it.
#[derive(Default)]
struct Updates {
    update: Option<Update>,
    /// The loop of checks. Dropping it stops them.
    checks: Option<Task<()>>,
    /// The program file the app started from, once it differs from the file at launch.
    changed_program: Option<PathBuf>,
}

impl Global for Updates {}

/// The Update that the toolbar, the palette and the About dialog offer, if there is one.
pub(crate) fn update(cx: &App) -> Option<&Update> {
    cx.try_global::<Updates>()?.update.as_ref()
}

/// What the Update button and the palette offer: the install of the Update, or a restart once an
/// install changed the program file.
pub(crate) fn offer(cx: &App) -> Option<Offer<'_>> {
    let updates = cx.try_global::<Updates>()?;
    let checks = Build::CURRENT.checks(settings::config(cx).check_for_updates);
    update::offer(
        updates.update.as_ref(),
        updates.changed_program.is_some(),
        checks,
    )
}

/// The program file the app started from, once an install changed it.
pub(crate) fn changed_program(cx: &App) -> Option<&Path> {
    cx.try_global::<Updates>()?.changed_program.as_deref()
}

/// Records that an install changed the program file at `program` and redraws every window, so
/// each toolbar's Update button offers the restart. The window tests call it in place of the
/// watch.
pub(crate) fn set_program_changed(program: PathBuf, cx: &mut App) {
    cx.default_global::<Updates>().changed_program = Some(program);
    cx.refresh_windows();
}

/// Records what a check found and redraws every window, so each toolbar shows the Update button
/// or hides it. The window tests call it in place of a check.
pub(crate) fn set_update(update: Option<Update>, cx: &mut App) {
    let updates = cx.default_global::<Updates>();
    if updates.update != update {
        updates.update = update;
        cx.refresh_windows();
    }
}

/// Starts the checks when the config file has them on, follows each reload of the file, and
/// starts the watch of the program file in an Installed Ruta.
pub(crate) fn start(cx: &mut App) {
    follow_settings(cx);
    cx.observe_global::<Settings>(follow_settings).detach();
    if Build::CURRENT.watches_program_file() {
        watch_program_file(cx);
    }
}

/// Starts the checks when the settings turn them on, so a reload to `true` checks at once,
/// and stops them and takes away the Update when the settings turn them off.
fn follow_settings(cx: &mut App) {
    let checks = Build::CURRENT.checks(settings::config(cx).check_for_updates);
    let running = cx
        .try_global::<Updates>()
        .is_some_and(|updates| updates.checks.is_some());
    match checks.reload(running) {
        Reload::StartChecks => {
            let checks = check_every_day(cx);
            cx.default_global::<Updates>().checks = Some(checks);
        }
        Reload::Keep => {}
        // Each window redraws on a change of the settings, and the redraw hides the button.
        Reload::TurnOff => {
            let updates = cx.default_global::<Updates>();
            updates.checks = None;
            updates.update = None;
        }
    }
}

/// Checks for an Update now and then once a day of wall-clock time, with `curl` off the main
/// thread.
fn check_every_day(cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            let checked = SystemTime::now();
            let answer = cx
                .background_spawn(async { update::latest_release() })
                .await;
            // A failed request or a missing curl keeps what the last check found
            // (`docs/design.md`, Updates), and the next check tries again.
            if let Ok(json) = answer {
                let found = update::update(&json, crate::VERSION);
                cx.update(|cx| set_update(found, cx));
            }
            while !update::is_check_due(checked, SystemTime::now()) {
                cx.background_executor().timer(CLOCK_READ_INTERVAL).await;
            }
        }
    })
}

/// Reads the program file at launch and then every `WATCH_INTERVAL` off the main thread, until
/// an install changes it.
fn watch_program_file(cx: &mut App) {
    cx.spawn(async move |cx| {
        let at_launch = cx
            .background_spawn(async {
                // On Linux the path reads `ruta (deleted)` once an install replaced the file,
                // so the app takes it once, at launch.
                let program = std::env::current_exe().context("finding the program file")?;
                let file = update::read_program_file(&program)?;
                anyhow::Ok((Arc::<Path>::from(program), file))
            })
            .await;
        // Without the program file at launch there is nothing to compare with, and Ruta
        // offers no restart.
        let Ok((program, at_launch)) = at_launch else {
            return;
        };
        loop {
            cx.background_executor().timer(WATCH_INTERVAL).await;
            let path = Arc::clone(&program);
            // A file that can't be read is missing for the comparison, which waits for the
            // install to put the new file in place.
            let now = cx
                .background_spawn(async move { update::read_program_file(&path).ok() })
                .await;
            if at_launch.has_changed(now.as_ref()) {
                cx.update(|cx| set_program_changed(program.to_path_buf(), cx));
                return;
            }
        }
    })
    .detach();
}
