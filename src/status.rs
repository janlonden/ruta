//! A terminal's title and its mark, from `docs/design.md`, section "Titles and marks". This
//! module is in the pure core. The arrangement keeps one status per terminal, and a round of
//! `status_poll` passes the command in each terminal's foreground and the last command its
//! shell reported to `Arrangement::poll`.

use std::time::{Duration, Instant};

use crate::grid::TerminalId;
use crate::shell_integration::{EndedCommand, ExitStatus};
use crate::status_poll::STATUS_INTERVAL;

/// What a terminal shows next to its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The shell waits at its prompt.
    Idle,
    /// The shell has a command in the foreground.
    Running,
    /// The program rang the bell, and the terminal hasn't been the focused terminal of the
    /// active window since.
    Attention,
    /// A command ended while the terminal wasn't the focused terminal of the active window.
    Ended(Ending),
}

/// How the command of an ended mark ended. Red always means a known failure, so a command
/// whose exit status is unknown counts as finished (`docs/design.md`, "Titles and marks").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The shell reported a nonzero exit code.
    Failed,
    /// The shell reported a clean exit, or no exit status.
    Finished,
}

/// Where a terminal is when its program rings the bell or its command ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The focused terminal of the active window.
    Focused,
    /// Another terminal of the active window, on the grid or minimized.
    InActiveWindow,
    /// A terminal of a window that isn't the active window.
    InInactiveWindow,
}

/// What a bell does to a terminal that gets the attention mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bell {
    /// The status with the attention mark.
    pub(crate) status: Status,
    /// Whether the terminal posts a notification, because its window isn't the active
    /// window (`docs/design.md`, "Notifications").
    pub(crate) notifies: bool,
}

/// What a round of the window's status poll found in one terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Found<'a> {
    /// The name of the command in the foreground, or `None` while the shell is idle.
    pub(crate) command: Option<&'a str>,
    /// When the `C` mark of the command that runs now arrived, or `None` when the shell's last
    /// OSC 133 mark of a command was a `D` mark or it printed none.
    pub(crate) command_start: Option<Instant>,
    /// The last command whose end the shell reported with an OSC 133 `D` mark.
    pub(crate) last_ended: Option<EndedCommand>,
}

/// One round of the window's status poll: when it ran, and the run time from which a command
/// that ends in a terminal on the grid gets the ended mark, from `notify-after-seconds`. Zero
/// gives no mark on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Round {
    pub(crate) now: Instant,
    pub(crate) notify_after: Duration,
}

/// Where a terminal is at a round of the status poll, with the round. The two decide the
/// ended mark of a command that the round finds ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    place: Place,
    round: Round,
}

/// The text of the notification of an ended mark (`docs/design.md`, "Notifications").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EndedNotification {
    /// The terminal's title while the command ran.
    pub(crate) title: String,
    /// "Finished" or "Failed with exit code <n>".
    pub(crate) body: String,
}

/// The command of an ended mark.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ended {
    /// The command's name, which titles the terminal while the mark is on. `None` for a
    /// command that ended between two polls, which only its shell's marks tell of.
    command: Option<String>,
    /// The terminal's title while the command ran, which titles the notification.
    title: String,
    exit_status: ExitStatus,
    /// When the poll saw the command end.
    at: Instant,
    notification: Notification,
}

/// Whether an ended mark has a notification. A command posts one notification, so one that
/// waits for its exit status shows the mark at once and posts at the next round of the poll
/// (`docs/design.md`, "Notifications").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notification {
    /// The command ran shorter than `notify-after-seconds`.
    Without,
    /// The poll saw the command end before its shell's `D` mark arrived, and the next round
    /// takes the exit status if the mark arrived by then.
    Waiting,
    /// The notification may be on screen.
    Posted,
}

/// A terminal with its title and mark, as the Shelf and the command palette list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TitledTerminal {
    /// The terminal.
    pub(crate) id: TerminalId,
    /// Its title.
    pub(crate) title: String,
    /// Its mark.
    pub(crate) mark: Mark,
}

/// The most characters of a title that a program sets which the app keeps.
pub(crate) const PROGRAM_TITLE_LENGTH: usize = 200;

/// `text` that a program sent, without its control characters and cut at `length`
/// characters. Any program can send text, and a title row or a notification shows it.
pub(crate) fn program_text(text: &str, length: usize) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(length)
        .collect()
}

/// A terminal's title and mark, and what they come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Status {
    shell: String,
    /// The name of the command in the foreground, while there is one.
    command: Option<String>,
    /// When a round of the poll first saw the command in the foreground. `None` until a
    /// round sees the command that a minimize took.
    seen_running_since: Option<Instant>,
    /// Whether the terminal's shell printed a `C` mark for the command before the round that
    /// first saw it, so the shell prints a `D` mark of its own when the command ends.
    started_by_shell: bool,
    name: Option<String>,
    /// The title the program set with OSC 0 or OSC 2, until it resets it.
    program_title: Option<String>,
    /// The title at the last round that saw the command running, which titles the
    /// notification of its ended mark. A shell may set its prompt's title before the round
    /// that sees the command end.
    running_title: Option<String>,
    minimized: bool,
    /// The command of the ended mark.
    ended: Option<Ended>,
    /// When the `D` mark that the last poll found arrived, so the next poll knows a new one.
    seen_report: Option<Instant>,
    /// When the poll saw the last command end before its shell's `D` mark arrived. The `D`
    /// mark that arrives next tells that command's exit status.
    awaits_report: Option<Instant>,
    /// The exit status of a `D` mark that the round which saw the command end set aside,
    /// because its `C` mark came more than one round after the round that first saw the
    /// command. The next round gives it to the ended mark, unless a newer `D` mark arrived by
    /// then.
    held_exit: Option<ExitStatus>,
    /// Whether the program rang the bell, and the terminal hasn't been the focused terminal
    /// of the active window since.
    attention: bool,
}

impl Status {
    /// The status of a terminal whose shell has the given name, such as `zsh`.
    pub(crate) fn new(shell: &str) -> Status {
        Status {
            shell: shell.to_string(),
            command: None,
            seen_running_since: None,
            started_by_shell: false,
            name: None,
            program_title: None,
            running_title: None,
            minimized: false,
            ended: None,
            seen_report: None,
            awaits_report: None,
            held_exit: None,
            attention: false,
        }
    }

    /// Takes the title the program set, or `None` when it reset its title. An empty title
    /// resets it too, as in xterm. Any program can set a title, so control characters drop
    /// and the title stops at `PROGRAM_TITLE_LENGTH` characters, which keeps a title row and
    /// the window's title readable. Returns `None` when the title stays the same, because a
    /// shell may set it at every prompt.
    #[must_use]
    pub(crate) fn set_program_title(&self, title: Option<&str>) -> Option<Status> {
        let program_title = title
            .map(|title| program_text(title, PROGRAM_TITLE_LENGTH))
            .filter(|title| !title.is_empty());
        (program_title != self.program_title).then(|| Status {
            program_title,
            ..self.clone()
        })
    }

    /// Takes what a round of the poll found in a terminal at `place`. Returns `None` when
    /// nothing changed.
    ///
    /// A command ends when the poll sees the foreground go idle, or when its shell reports
    /// its end with `C` and `D` marks between two rounds. A `D` mark that arrives while a
    /// command runs belongs to a shell inside it, such as one behind ssh, and doesn't count
    /// (`docs/design.md`, "Titles and marks").
    #[must_use]
    pub(crate) fn poll(&self, found: Found, place: Place, round: Round) -> Option<Status> {
        let seen_report = found.last_ended.map(|report| report.at);
        // The poll runs twice a second for every terminal, and most rounds find what the
        // last one found.
        let same_command = self.command.as_deref() == found.command
            && (found.command.is_none()
                || (self.seen_running_since.is_some()
                    && self.running_title.as_deref() == Some(self.title())));
        let waiting = self
            .ended
            .as_ref()
            .filter(|ended| ended.notification == Notification::Waiting);
        if same_command
            && seen_report == self.seen_report
            && waiting.is_none()
            && self.held_exit.is_none()
        {
            return None;
        }
        let report = found
            .last_ended
            .filter(|report| Some(report.at) != self.seen_report);
        let moment = Moment { place, round };
        // A held exit status lasts one round.
        let unheld = Status {
            held_exit: None,
            ..self.clone()
        };
        let status = match (self.command.as_deref(), found.command) {
            (_, Some(command)) => unheld.running(command, &found, report.is_some(), round.now),
            (Some(_), None) => unheld.end(report, moment),
            (None, None) => match (report, self.held_exit) {
                (Some(report), _) => unheld.reported(report, moment),
                (None, Some(exit_status)) => unheld.with_exit_status(exit_status),
                (None, None) => unheld,
            },
        };
        let running_title = status.command.is_some().then(|| status.title().to_string());
        // A round after the one that saw the command end posts the notification that waited
        // for the exit status, with or without it.
        let ended = status.ended.map(|ended| match waiting {
            Some(waiting) if waiting.at == ended.at => Ended {
                notification: Notification::Posted,
                ..ended
            },
            _ => ended,
        });
        let status = Status {
            running_title,
            ended,
            seen_report,
            ..status
        };
        (status != *self).then_some(status)
    }

    /// Whether the notification of the ended mark waits for the next round of the poll.
    pub(crate) fn has_waiting_notification(&self) -> bool {
        self.ended
            .as_ref()
            .is_some_and(|ended| ended.notification == Notification::Waiting)
    }

    /// Whether `command` in the foreground is a command that no round of the poll saw in the
    /// terminal yet, such as one the user just started. A minimize takes the command in the
    /// foreground before any round sees it, and that command is still new.
    pub(crate) fn is_new_command(&self, command: &str) -> bool {
        self.has_other_command(command) || self.seen_running_since.is_none()
    }

    /// Whether the status has no command or another command than `command`.
    fn has_other_command(&self, command: &str) -> bool {
        self.command.as_deref() != Some(command)
    }

    /// The status with `command` in the foreground at `now`. A new command clears the ended
    /// mark, and one command that follows another keeps the run time going. When a `D` mark
    /// arrived since the last round, `reported`, the old command ended and the shell started
    /// the new one, so the new one's run time starts afresh and its own `D` mark counts
    /// (`docs/design.md`, "Titles and marks").
    fn running(&self, command: &str, found: &Found, reported: bool, now: Instant) -> Status {
        let new_command = self.has_other_command(command);
        let goes_on = self.command.is_some() && !(new_command && reported);
        let (seen_running_since, started_by_shell) =
            match self.seen_running_since.filter(|_| goes_on) {
                Some(since) => (since, self.started_by_shell),
                None => (now, found.command_start.is_some()),
            };
        let ended = if new_command {
            None
        } else {
            self.ended.clone()
        };
        Status {
            command: Some(command.to_string()),
            seen_running_since: Some(seen_running_since),
            started_by_shell,
            ended,
            awaits_report: None,
            ..self.clone()
        }
    }

    /// The status once the poll saw the command end, with the shell's report of its end if
    /// one arrived since the last round. A report whose `C` mark arrived more than one round
    /// after the round that first saw the command running belongs to a shell inside it, such
    /// as one behind ssh that printed its `D` mark just before ssh ended. The terminal's own
    /// shell reports later. Its own `C` mark can reach the window a few ms after a round that
    /// sees the command, so one within a round still counts.
    ///
    /// The terminal's own shell may have reported already, though, when the shell inside
    /// printed a `C` mark and no `D` mark, as zsh does at `exit` and any shell does when the
    /// connection drops. The two reports look the same until the next round: after the
    /// inside shell's report, the terminal's shell reports within milliseconds. So when the
    /// terminal's shell started the command, the next round takes the set-aside exit status
    /// unless a newer `D` mark arrived (`docs/design.md`, "Titles and marks").
    fn end(&self, report: Option<EndedCommand>, moment: Moment) -> Status {
        let (report, set_aside) = match report {
            Some(report)
                if report.started().zip(self.seen_running_since).is_some_and(
                    |(started, seen_running_since)| started > seen_running_since + STATUS_INTERVAL,
                ) =>
            {
                (None, Some(report))
            }
            report => (report, None),
        };
        let held_exit = set_aside
            .filter(|_| self.started_by_shell)
            .map(|report| report.exit_status);
        let now = moment.round.now;
        let polled_run_time = now.duration_since(self.seen_running_since.unwrap_or(now));
        let run_time = report
            .and_then(|report| report.run_time)
            .unwrap_or(polled_run_time);
        let exit_status = report.map(|report| report.exit_status);
        Status {
            ended: self.ending(self.command.clone(), exit_status, run_time, moment),
            command: None,
            seen_running_since: None,
            started_by_shell: false,
            awaits_report: report.is_none().then_some(now),
            held_exit,
            ..self.clone()
        }
    }

    /// The status once the shell reported the end of a command while the poll saw no command
    /// in the foreground.
    fn reported(&self, report: EndedCommand, moment: Moment) -> Status {
        let started = report.started();
        let of_ended_command = self
            .awaits_report
            .is_some_and(|ended| started.is_none_or(|started| started <= ended));
        if of_ended_command {
            return self.with_exit_status(report.exit_status);
        }
        // A `D` mark without a `C` mark comes from a prompt that prints one at every prompt.
        let Some(run_time) = report.run_time else {
            return self.clone();
        };
        Status {
            ended: self.ending(None, Some(report.exit_status), run_time, moment),
            awaits_report: None,
            ..self.clone()
        }
    }

    /// The status once the command that the poll saw end before its `D` mark gets
    /// `exit_status`.
    fn with_exit_status(&self, exit_status: ExitStatus) -> Status {
        let ended = self.ended.clone().map(|ended| Ended {
            exit_status,
            ..ended
        });
        Status {
            ended,
            awaits_report: None,
            ..self.clone()
        }
    }

    /// The ended mark of a command that ran for `run_time` and ended at `moment` with
    /// `exit_status`, `None` until its shell reports it, or `None` when it gets no mark. A
    /// minimized terminal gets the mark for every command, and one on the grid for a command
    /// that ran at least the threshold. The focused terminal of the active window gets none
    /// (`docs/design.md`, "Titles and marks").
    fn ending(
        &self,
        command: Option<String>,
        exit_status: Option<ExitStatus>,
        run_time: Duration,
        moment: Moment,
    ) -> Option<Ended> {
        let notify_after = moment.round.notify_after;
        let long = !notify_after.is_zero() && run_time >= notify_after;
        let marked = self.minimized || (long && moment.place != Place::Focused);
        let notification = match (long, exit_status) {
            (false, _) => Notification::Without,
            (true, None) => Notification::Waiting,
            (true, Some(_)) => Notification::Posted,
        };
        marked.then(|| Ended {
            command,
            title: self
                .running_title
                .clone()
                .unwrap_or_else(|| self.title().to_string()),
            exit_status: exit_status.unwrap_or_default(),
            at: moment.round.now,
            notification,
        })
    }

    /// The status of the terminal once it is minimized.
    #[must_use]
    pub(crate) fn minimize(&self) -> Status {
        Status {
            minimized: true,
            ..self.clone()
        }
    }

    /// Minimizes the terminal with `command` in the foreground, which a command typed just
    /// before minimizing makes newer than the last poll. The next poll takes the start of
    /// such a command.
    #[must_use]
    pub(crate) fn minimize_with(&self, command: Option<&str>) -> Status {
        if self.command.as_deref() == command {
            return self.minimize();
        }
        Status {
            command: command.map(str::to_string),
            seen_running_since: None,
            ..self.minimize()
        }
    }

    /// Removes the ended mark.
    #[must_use]
    pub(crate) fn restore(&self) -> Status {
        Status {
            minimized: false,
            ended: None,
            ..self.clone()
        }
    }

    /// Gives the terminal a title of its own. An empty one returns to the automatic title.
    #[must_use]
    pub(crate) fn rename(&self, name: &str) -> Status {
        let name = name.trim();
        Status {
            name: (!name.is_empty()).then(|| name.to_string()),
            ..self.clone()
        }
    }

    /// Takes a bell from the program of a terminal at `place`. Returns `None` when the
    /// terminal is the focused terminal of the active window or has the mark already, so a
    /// terminal posts one notification per mark.
    #[must_use]
    pub(crate) fn ring(&self, place: Place) -> Option<Bell> {
        let notifies = match place {
            Place::Focused => return None,
            Place::InActiveWindow => false,
            Place::InInactiveWindow => true,
        };
        (!self.attention).then(|| Bell {
            status: Status {
                attention: true,
                ..self.clone()
            },
            notifies,
        })
    }

    /// The status once the terminal is the focused terminal of the active window, without
    /// the attention mark and the ended mark. Returns `None` when it had neither.
    #[must_use]
    pub(crate) fn see(&self) -> Option<Status> {
        (self.attention || self.ended.is_some()).then(|| Status {
            attention: false,
            ended: None,
            ..self.clone()
        })
    }

    /// Whether the terminal has the attention mark, even while the ended mark hides it.
    pub(crate) fn has_attention(&self) -> bool {
        self.attention
    }

    /// The command of the ended mark, while the mark has a notification that may be on
    /// screen.
    fn notifying_ended(&self) -> Option<&Ended> {
        self.ended
            .as_ref()
            .filter(|ended| ended.notification == Notification::Posted)
    }

    /// Whether the ended mark has a notification, which may be on screen.
    pub(crate) fn has_ended_notification(&self) -> bool {
        self.notifying_ended().is_some()
    }

    /// Whether the ended mark has a notification that `before`, the terminal's status before
    /// a change, didn't have. An exit status that arrives later changes the mark and not the
    /// notification, so a command posts one. Every change of the arrangement asks, a step of
    /// an edge drag too, so this compares without making the text.
    pub(crate) fn has_new_ended_notification(&self, before: Option<&Status>) -> bool {
        let posted_at = |status: &Status| status.notifying_ended().map(|ended| ended.at);
        let after = posted_at(self);
        after.is_some() && before.and_then(posted_at) != after
    }

    /// The text of the notification of the ended mark, while the mark has one.
    pub(crate) fn ended_notification(&self) -> Option<EndedNotification> {
        let ended = self.notifying_ended()?;
        let body = failure_code(ended.exit_status).map_or_else(
            || "Finished".to_string(),
            |code| format!("Failed with exit code {code}"),
        );
        Some(EndedNotification {
            title: ended.title.clone(),
            body,
        })
    }

    /// The title given by a rename, if any.
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The rename, else the command of the ended mark, else the title the program set, else
    /// the command in the foreground, else the shell's name. The ended mark's command comes
    /// before the program's title, because a shell such as fish sets a title at every prompt
    /// (`docs/design.md`, "Titles and marks").
    pub(crate) fn title(&self) -> &str {
        self.name
            .as_deref()
            .or(self
                .ended
                .as_ref()
                .and_then(|ended| ended.command.as_deref()))
            .or(self.program_title.as_deref())
            .or(self.command.as_deref())
            .unwrap_or(&self.shell)
    }

    /// The mark: the first of ended, attention, running and idle that applies. Attention
    /// outranks running because a program that waits for the user keeps running, and ended
    /// outranks attention because the command that rang is gone.
    pub(crate) fn mark(&self) -> Mark {
        if let Some(ended) = &self.ended {
            Mark::Ended(
                failure_code(ended.exit_status).map_or(Ending::Finished, |_| Ending::Failed),
            )
        } else if self.attention {
            Mark::Attention
        } else if self.command.is_some() {
            Mark::Running
        } else {
            Mark::Idle
        }
    }
}

/// The exit code of a command that failed, or `None` after a clean exit and when the exit
/// status is unknown. Red always means a known failure, so an unknown exit status counts as
/// finished (`docs/design.md`, "Titles and marks").
fn failure_code(exit_status: ExitStatus) -> Option<i32> {
    match exit_status {
        ExitStatus::Failed(code) => Some(code),
        ExitStatus::Clean | ExitStatus::Unknown => None,
    }
}

#[cfg(test)]
mod tests;
