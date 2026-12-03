//! The Update that the app has found, and the checks that look for one at launch and then
//! every 24 hours (`docs/design.md`, Updates). This module is in the shell. The state is a
//! GPUI global, because the checks belong to the app and not to a window.

use std::time::Duration;

use gpui::{App, AppContext, Global, Task};

use crate::settings::{self, Settings};
use crate::update::{self, Build, Update};

/// How long the app waits after a check before the next one.
const CHECK_INTERVAL: Duration = Duration::from_hours(24);

/// The Update the last check found, and the checks while they run.
#[derive(Default)]
struct Updates {
    update: Option<Update>,
    /// The loop of checks. Dropping it stops them.
    checks: Option<Task<()>>,
}

impl Global for Updates {}

/// The Update that the toolbar, the palette and the About dialog offer, if there is one.
pub(crate) fn update(cx: &App) -> Option<&Update> {
    cx.try_global::<Updates>()?.update.as_ref()
}

/// Records what a check found and redraws every window, so each toolbar shows the update pill
/// or hides it. The window tests call it in place of a check.
pub(crate) fn set_update(update: Option<Update>, cx: &mut App) {
    let updates = cx.default_global::<Updates>();
    if updates.update != update {
        updates.update = update;
        cx.refresh_windows();
    }
}

/// Starts the checks when the config file has them on, and follows each reload of the file.
pub(crate) fn start(cx: &mut App) {
    follow_settings(cx);
    cx.observe_global::<Settings>(follow_settings).detach();
}

/// Starts the checks when the settings turn them on, so a reload to `true` checks at once,
/// and stops them and hides the Update when the settings turn them off.
fn follow_settings(cx: &mut App) {
    let check_for_updates = settings::config(cx).check_for_updates;
    let checking = cx.default_global::<Updates>().checks.is_some();
    if !Build::CURRENT.checks(check_for_updates) {
        cx.global_mut::<Updates>().checks = None;
    } else if !checking {
        let checks = check_every_day(cx);
        cx.global_mut::<Updates>().checks = Some(checks);
    }
    if !check_for_updates {
        set_update(None, cx);
    }
}

/// Checks for an Update now and then every `CHECK_INTERVAL`, with `curl` off the main thread.
fn check_every_day(cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            let answer = cx
                .background_spawn(async { update::latest_release() })
                .await;
            // A failed request or a missing curl shows nothing (`docs/design.md`, Updates),
            // and the next check tries again.
            if let Ok(json) = answer {
                let found = update::update(&json, crate::VERSION);
                cx.update(|cx| set_update(found, cx));
            }
            cx.background_executor().timer(CHECK_INTERVAL).await;
        }
    })
}
