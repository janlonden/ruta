//! The theme on trial that every window shows in place of the config file's, from
//! `docs/design.md`, section "Choose theme". This module is in the shell. It holds the trial as
//! a GPUI global, because one trial shows in every window, and refreshes the windows when it
//! changes. Its child `rules` decides what each change does.

use gpui::{App, Global, WindowId};

use crate::colors::Theme;
use crate::themes::Appearance;

pub(crate) mod rules;

pub(crate) use rules::Change;
use rules::ThemeTrial;

/// The theme on trial of the app, with the window whose "Choose theme" selected it.
#[derive(Default)]
struct OnTrial(ThemeTrial<WindowId>);

impl Global for OnTrial {}

/// Applies `change` to the theme on trial, and redraws every window if the theme that shows
/// changed.
pub(crate) fn change(change: Change<WindowId>, cx: &mut App) {
    let trial = cx
        .try_global::<OnTrial>()
        .map_or_else(ThemeTrial::default, |on_trial| on_trial.0.clone());
    let changed = trial.clone().apply(change);
    if changed != trial {
        cx.set_global(OnTrial(changed));
        cx.refresh_windows();
    }
}

/// The theme on trial and its appearance, or `None` while the config file's theme shows.
pub(crate) fn shown(cx: &App) -> Option<(Appearance, &Theme)> {
    cx.try_global::<OnTrial>()?.0.shown()
}
