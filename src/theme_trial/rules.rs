//! When the theme on trial shows and when it ends (`docs/design.md`, Choose theme): the theme
//! that "Choose theme" selects shows until that box closes or its window goes away, and the
//! theme that Enter keeps shows until the config file is read or its write fails. This module is
//! in the pure core. The shell hands each change to `ThemeTrial::apply`.

use crate::colors::Theme;
use crate::themes::Appearance;

/// The theme on trial of every window, or none. `W` names a window, so the rules hold whatever
/// the shell's windows are.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThemeTrial<W> {
    trial: Option<Trial<W>>,
}

/// A theme that shows in place of the config file's, and the appearance it belongs to.
#[derive(Clone, Debug, PartialEq)]
struct Trial<W> {
    appearance: Appearance,
    theme: Theme,
    ends: Ends<W>,
}

/// Which changes end a trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends<W> {
    /// The close of "Choose theme" in the window that selected the theme, or that window going
    /// away. A close in another window leaves it.
    WithPickerOf(W),
    /// The read of the config file that names the kept theme, or a failed write of it, so the
    /// old theme doesn't show while the file is written.
    WithReload,
}

impl<W> Default for ThemeTrial<W> {
    fn default() -> Self {
        ThemeTrial { trial: None }
    }
}

/// What happens to the theme on trial.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change<W> {
    /// "Choose theme" in the window `owner` selected `theme` of `appearance`. It takes the
    /// place of any trial before it.
    Select {
        owner: W,
        appearance: Appearance,
        theme: Theme,
    },
    /// Enter in "Choose theme" kept `theme`, which the window shows for `appearance`. The close
    /// of the box doesn't end it, whether the close comes before or after.
    Keep {
        appearance: Appearance,
        theme: Theme,
    },
    /// "Choose theme" closed in this window.
    PickerClosed(W),
    /// This window went away.
    WindowGone(W),
    /// The config file was read.
    ConfigRead,
    /// A write of the config file failed.
    WriteFailed,
}

impl<W: Copy + PartialEq> ThemeTrial<W> {
    /// The theme on trial after `change`.
    #[must_use]
    pub(crate) fn apply(self, change: Change<W>) -> Self {
        let trial = match change {
            Change::Select {
                owner,
                appearance,
                theme,
            } => Some(Trial {
                appearance,
                theme,
                ends: Ends::WithPickerOf(owner),
            }),
            Change::Keep { appearance, theme } => Some(Trial {
                appearance,
                theme,
                ends: Ends::WithReload,
            }),
            Change::PickerClosed(window) | Change::WindowGone(window) => self
                .trial
                .filter(|trial| trial.ends != Ends::WithPickerOf(window)),
            Change::ConfigRead | Change::WriteFailed => {
                self.trial.filter(|trial| trial.ends != Ends::WithReload)
            }
        };
        ThemeTrial { trial }
    }

    /// The theme on trial and its appearance, or `None` while the config file's theme shows.
    pub(crate) fn shown(&self) -> Option<(Appearance, &Theme)> {
        self.trial
            .as_ref()
            .map(|trial| (trial.appearance, &trial.theme))
    }
}

#[cfg(test)]
mod tests;
