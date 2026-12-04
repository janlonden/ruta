//! Ruta's offer to turn on Claude Code's bell: what Claude Code's settings file said when Ruta
//! last read it, whether the toolbar shows the bell pill, the question, and the write after
//! "Turn on" (`docs/design.md`, Claude Code's bell). This module is in the shell. The state is
//! a GPUI global, because the file belongs to the app and not to a window.

use std::path::PathBuf;

use gpui::{App, AppContext, Global, PromptLevel, Window};

use crate::claude_settings::{self, ANSWERS, DETAIL, QUESTION, Reading, file};
use crate::window::home_folder;

/// Claude Code's settings file, what it said when Ruta last read it, and why the last "Turn
/// on" wrote nothing.
#[derive(Default)]
pub(crate) struct ClaudeBell {
    path: Option<PathBuf>,
    /// `None` until the first read ends, and after a read that failed.
    reading: Option<Reading>,
    /// The heading and the line that the problems box shows.
    problem: Option<(String, String)>,
    /// Whether a terminal has run Claude Code since the launch, which brings the bell pill.
    claude_code_seen: bool,
    /// Whether the user answered "Not now", which hides the bell pill for good. The state file
    /// keeps it.
    declined: bool,
}

impl Global for ClaudeBell {}

/// Finds Claude Code's settings file from `CLAUDE_CONFIG_DIR` or the home folder and reads it.
pub(crate) fn start(cx: &mut App) {
    let config_dir = std::env::var_os("CLAUDE_CONFIG_DIR");
    start_at(
        claude_settings::settings_path(config_dir.as_deref(), &home_folder()),
        cx,
    );
}

/// Reads the settings file at `path` off the main thread. The window tests call it with a file
/// in a scratch folder.
pub(crate) fn start_at(path: PathBuf, cx: &mut App) {
    cx.default_global::<ClaudeBell>().path = Some(path);
    read(cx);
}

/// Reads the settings file again off the main thread. A file that reads as an offer or a
/// choice takes away the problem that the last "Turn on" left.
pub(crate) fn read(cx: &mut App) {
    let Some(path) = cx
        .try_global::<ClaudeBell>()
        .and_then(|bell| bell.path.clone())
    else {
        return;
    };
    cx.spawn(async move |cx| {
        let text = cx.background_spawn(async move { file::text(&path) }).await;
        // Without the file's text Ruta can't tell whether to offer the bell, so it keeps what
        // it knew.
        let reading = match text {
            Ok(text) => claude_settings::read(text.as_deref()),
            Err(error) => {
                eprintln!("ruta: Claude Code's settings: {error:#}");
                return;
            }
        };
        cx.update(|cx| {
            let bell = cx.default_global::<ClaudeBell>();
            if !matches!(reading, Reading::Problem(_)) {
                bell.problem = None;
            }
            bell.reading = Some(reading);
        });
    })
    .detach();
}

/// Reads the settings file again once a terminal starts Claude Code, so a change made outside
/// Ruta counts, and lets the toolbar show the bell pill while the file offers the bell.
pub(crate) fn claude_code_started(cx: &mut App) {
    cx.default_global::<ClaudeBell>().claude_code_seen = true;
    read(cx);
}

/// Whether the toolbar shows the bell pill.
pub(crate) fn shows_pill(cx: &App) -> bool {
    cx.try_global::<ClaudeBell>()
        .is_some_and(|bell| bell.claude_code_seen && !bell.declined)
        && is_offered(cx)
}

/// Whether the user answered "Not now", as the state file keeps it.
pub(crate) fn is_declined(cx: &App) -> bool {
    cx.try_global::<ClaudeBell>()
        .is_some_and(|bell| bell.declined)
}

/// Takes the answer "Not now" from the state file.
pub(crate) fn set_declined(declined: bool, cx: &mut App) {
    cx.default_global::<ClaudeBell>().declined = declined;
}

/// Whether the palette offers to turn on the bell.
pub(crate) fn is_offered(cx: &App) -> bool {
    cx.try_global::<ClaudeBell>()
        .is_some_and(|bell| bell.reading == Some(Reading::Offer))
}

/// The heading and the line that the problems box shows after a "Turn on" that wrote nothing.
pub(crate) fn problem(cx: &App) -> Option<&(String, String)> {
    cx.try_global::<ClaudeBell>()?.problem.as_ref()
}

/// Asks the question, and after "Turn on" turns the bell on in the file off the main thread.
/// "Not now" hides the bell pill for good.
pub(crate) fn ask(window: &mut Window, cx: &mut App) {
    let Some(path) = cx
        .try_global::<ClaudeBell>()
        .and_then(|bell| bell.path.clone())
    else {
        return;
    };
    let answer = window.prompt(PromptLevel::Info, QUESTION, Some(DETAIL), &ANSWERS, cx);
    cx.spawn(async move |cx| {
        match answer.await {
            Ok(0) => {}
            Ok(_) => {
                cx.update(|cx| set_declined(true, cx));
                return;
            }
            // The prompt went away without an answer, as when its window closed.
            Err(_) => return,
        }
        let written = cx
            .background_spawn({
                let path = path.clone();
                async move { file::turn_on(&path) }
            })
            .await;
        let problem = match written {
            Ok(Reading::Offer | Reading::Chosen) => None,
            Ok(Reading::Problem(problem)) => Some(problem.line()),
            Err(error) => Some(format!("{error:#}")),
        };
        cx.update(|cx| {
            let bell = cx.default_global::<ClaudeBell>();
            // The file now says `terminal_bell`, or a value that the user chose. After a
            // problem the command stays, so the user can run it again once the file is fixed.
            match problem {
                None => {
                    bell.reading = Some(Reading::Chosen);
                    bell.problem = None;
                }
                Some(line) => {
                    bell.problem = Some((claude_settings::problem_heading(&path), line));
                }
            }
        });
    })
    .detach();
}
