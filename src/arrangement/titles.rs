//! Each terminal's title and mark in the arrangement, from `docs/design.md`, section "Titles
//! and marks", and what the window does outside the arrangement when they change. This module
//! is in the pure core. `Status` decides the title and mark of one terminal, and this module
//! keeps one per terminal in step with the Shelf and the focus.

use std::rc::Rc;

use super::Arrangement;
use crate::grid::{Rect, TerminalId};
use crate::status::{EndedNotification, Found, Place, Round, Status, TitledTerminal};

/// A bell that gave a terminal the attention mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rung {
    /// The arrangement with the mark.
    pub(crate) arrangement: Arrangement,
    /// Whether the terminal posts a notification, because its window isn't the active window
    /// (`docs/design.md`, "Notifications").
    pub(crate) notifies: bool,
}

/// What the window does outside the arrangement after it changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// The titles of the minimized terminals changed, so the Window menu lists them again.
    pub(crate) minimized_titles_changed: bool,
    /// The terminals whose attention mark went away, because the user saw them or they
    /// closed. Their notifications go too.
    pub(crate) dismissed: Vec<TerminalId>,
    /// The terminals whose ended mark got a notification, one per mark. A post replaces the
    /// terminal's last one, such as the one of a command that ended between two rounds of the
    /// poll while the mark of an earlier command was on.
    pub(crate) posted_ended_notifications: Vec<(TerminalId, EndedNotification)>,
    /// The terminals whose ended mark with a notification went away, because the user saw
    /// them, a new command started or they closed.
    pub(crate) dismissed_ended_notifications: Vec<TerminalId>,
    /// What a launch restores changed: the grid, the Shelf, the focus or a rename.
    /// A title that a program set and the zoom aren't saved.
    pub(crate) saves: bool,
    /// Another terminal is the focused terminal, or none is, so the window sees the focused
    /// terminal, the sidebar follows its folder and the folder poll starts again
    /// (`docs/design.md`, Sidebar).
    pub(crate) focus_moved: bool,
}

impl Arrangement {
    /// The arrangement once the shell of terminal `id` has started, with the shell's name as
    /// its title, `name` as its rename, and minimized when it is on the Shelf.
    /// Returns `None` for a terminal that the arrangement doesn't have.
    #[must_use]
    pub(crate) fn started(&self, id: TerminalId, shell: &str, name: Option<&str>) -> Option<Self> {
        let minimized = self.minimized_rect(id).is_some();
        if self.grid.rect(id).is_none() && !minimized {
            return None;
        }
        let status = Status::new(shell);
        let status = match name {
            Some(name) => status.rename(name),
            None => status,
        };
        let status = if minimized { status.minimize() } else { status };
        Some(self.with_status(id, status))
    }

    /// The title and mark of terminal `id`, once its shell has started.
    pub(crate) fn status(&self, id: TerminalId) -> Option<&Status> {
        self.statuses.get(&id)
    }

    /// Takes what a round of the status poll found in each terminal in `found`, as
    /// `Status::poll` does. `window_active` says whether the window is the active window.
    /// Returns `None` when no terminal's status changed.
    #[must_use]
    pub(crate) fn poll(
        &self,
        found: &[(TerminalId, Found)],
        window_active: bool,
        round: Round,
    ) -> Option<Self> {
        let changed: Vec<(TerminalId, Status)> = found
            .iter()
            .filter_map(|(id, found)| {
                let place = self.place(*id, window_active);
                Some((*id, self.statuses.get(id)?.poll(*found, place, round)?))
            })
            .collect();
        (!changed.is_empty())
            .then(|| self.with_statuses_changed(|statuses| statuses.extend(changed)))
    }

    /// Whether a terminal's notification waits for the next round of the status poll.
    pub(crate) fn has_waiting_notification(&self) -> bool {
        self.statuses.values().any(Status::has_waiting_notification)
    }

    /// The commands in `found` that their terminal didn't have at the last round of the
    /// poll, such as one the user just started.
    pub(crate) fn new_commands<'a>(
        &'a self,
        found: &'a [(TerminalId, Found<'a>)],
    ) -> impl Iterator<Item = (TerminalId, &'a str)> {
        found.iter().filter_map(|(id, found)| {
            let command = found.command?;
            self.statuses
                .get(id)?
                .is_new_command(command)
                .then_some((*id, command))
        })
    }

    /// Where terminal `id` is, for a bell and for a command that ends.
    fn place(&self, id: TerminalId, window_active: bool) -> Place {
        match (window_active, self.focused == Some(id)) {
            (true, true) => Place::Focused,
            (true, false) => Place::InActiveWindow,
            (false, _) => Place::InInactiveWindow,
        }
    }

    /// Takes the title that the program in terminal `id` set, or `None` when it reset it, as
    /// `Status::set_program_title` does. Returns `None` when the title stays the same.
    #[must_use]
    pub(crate) fn set_program_title(&self, id: TerminalId, title: Option<&str>) -> Option<Self> {
        let status = self.statuses.get(&id)?.set_program_title(title)?;
        Some(self.with_status(id, status))
    }

    /// Gives terminal `id` a title of its own, as `Status::rename` does.
    #[must_use]
    pub(crate) fn rename(&self, id: TerminalId, name: &str) -> Option<Self> {
        let status = self.statuses.get(&id)?.rename(name);
        Some(self.with_status(id, status))
    }

    /// Takes a bell from the program of terminal `id`. Returns `None` when the terminal gets
    /// no attention mark: it is the focused terminal of the active window, or it has the mark
    /// already.
    #[must_use]
    pub(crate) fn ring(&self, id: TerminalId, window_active: bool) -> Option<Rung> {
        let bell = self
            .statuses
            .get(&id)?
            .ring(self.place(id, window_active))?;
        Some(Rung {
            arrangement: self.with_status(id, bell.status),
            notifies: bell.notifies,
        })
    }

    /// The arrangement once the user sees the focused terminal, which they do while its
    /// window is the active window, as `window_active` says. Returns `None` when the window
    /// isn't active, or the terminal had no attention mark and no ended mark to clear.
    #[must_use]
    pub(crate) fn see_focused(&self, window_active: bool) -> Option<Self> {
        let id = self.focused.filter(|_| window_active)?;
        let status = self.statuses.get(&id)?.see()?;
        Some(self.with_status(id, status))
    }

    /// The minimized terminals in the order of the Shelf, with their titles and marks.
    pub(crate) fn minimized_terminals(&self) -> Vec<TitledTerminal> {
        self.minimized
            .iter()
            .filter_map(|(id, _)| self.titled(*id))
            .collect()
    }

    /// The terminals on the grid, with their titles, marks and rectangles.
    pub(crate) fn grid_terminals(&self) -> Vec<(TitledTerminal, Rect)> {
        self.grid
            .terminals()
            .filter_map(|(id, rect)| Some((self.titled(id)?, rect)))
            .collect()
    }

    /// Terminal `id` with its title and mark, or `None` before its shell started.
    fn titled(&self, id: TerminalId) -> Option<TitledTerminal> {
        let status = self.statuses.get(&id)?;
        Some(TitledTerminal {
            id,
            title: status.title().to_string(),
            mark: status.mark(),
        })
    }

    /// The focused terminal's title, which the window takes, or `None` while no terminal has
    /// the focus.
    pub(crate) fn window_title(&self) -> Option<&str> {
        self.statuses.get(&self.focused?).map(Status::title)
    }

    /// The terminals with the attention mark, whose notifications may still be on screen.
    pub(crate) fn with_attention(&self) -> impl Iterator<Item = TerminalId> + '_ {
        self.statuses
            .iter()
            .filter(|(_, status)| status.has_attention())
            .map(|(id, _)| *id)
    }

    /// The terminals whose ended mark has a notification, which may still be on screen.
    pub(crate) fn with_ended_notification(&self) -> impl Iterator<Item = TerminalId> + '_ {
        self.statuses
            .iter()
            .filter(|(_, status)| status.has_ended_notification())
            .map(|(id, _)| *id)
    }

    /// Whether a launch would restore this arrangement differently from `before`
    /// (`saved::SavedWindow::new`). A step of an edge drag calls it, so it compares the
    /// renames only when the statuses aren't shared.
    fn restores_differently_from(&self, before: &Arrangement) -> bool {
        self.grid != before.grid
            || self.minimized != before.minimized
            || self.focused != before.focused
            || (!Rc::ptr_eq(&self.statuses, &before.statuses)
                && self.renames().ne(before.renames()))
    }

    /// Each terminal whose shell started, with its rename.
    fn renames(&self) -> impl Iterator<Item = (TerminalId, Option<&str>)> {
        self.statuses
            .iter()
            .map(|(id, status)| (*id, status.name()))
    }

    /// What the window does after the arrangement changed from `before` to this one.
    pub(crate) fn effects_since(&self, before: &Arrangement) -> Effects {
        let titles = |arrangement: &Arrangement| -> Vec<String> {
            arrangement
                .minimized_terminals()
                .into_iter()
                .map(|terminal| terminal.title)
                .collect()
        };
        let dismissed = before
            .with_attention()
            .filter(|id| !self.status(*id).is_some_and(Status::has_attention))
            .collect();
        // The text is made only for a notification that the window posts.
        let posted_ended_notifications = self
            .statuses
            .iter()
            .filter(|(id, status)| status.has_new_ended_notification(before.status(**id)))
            .filter_map(|(id, status)| Some((*id, status.ended_notification()?)))
            .collect();
        let dismissed_ended_notifications = before
            .with_ended_notification()
            .filter(|id| !self.status(*id).is_some_and(Status::has_ended_notification))
            .collect();
        Effects {
            minimized_titles_changed: titles(before) != titles(self),
            dismissed,
            posted_ended_notifications,
            dismissed_ended_notifications,
            saves: self.restores_differently_from(before),
            focus_moved: self.focused != before.focused,
        }
    }
}
