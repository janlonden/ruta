//! The settings that the app runs with, and the reload when the config file changes. This
//! module is in the shell, and the settings are a GPUI global. A file with problems keeps the
//! last good settings, and the global keeps the problems until the file is fixed, so every
//! window can show them.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use futures::FutureExt;
use futures::future::Shared;
use gpui::{App, AppContext, Global, Task};

use crate::actions;
use crate::command::Platform;
use crate::config::{self, Config, ConfigError, Problem};
use crate::font_size;
use crate::look;
use crate::preview::{DiffForm, Place};
use crate::theme_trial::{self, Change};
use crate::watch;

/// How long the reload waits after the file changes, because an editor may write it in
/// several steps.
const SETTLE: Duration = Duration::from_millis(100);

/// The last good settings and the problems of the file, if it has any.
pub(crate) struct Settings {
    config: Config,
    problems: Vec<Problem>,
}

impl Global for Settings {}

/// The change that the font size commands made to `font.size`, in pixels. It belongs to the
/// app and not to a window, and lives apart from `Settings` because a reload of the config
/// file replaces `Settings` and keeps the change.
pub(crate) struct FontSizeChange(i32);

impl Global for FontSizeChange {}

/// The form that every diff opens in: the last choice of the switch between side by side and
/// unified. It belongs to the app and not to a window (`docs/design.md`, Look).
pub(crate) struct DiffFormChoice(DiffForm);

impl Global for DiffFormChoice {}

/// The place that every preview opens in: the last move of a preview between over the window and
/// beside it. It belongs to the app and not to a window (`docs/design.md`, Look).
pub(crate) struct PreviewPlaceChoice(Place);

impl Global for PreviewPlaceChoice {}

/// The sidebar's width in every window, in characters, which a drag of its edge sets, or
/// `None` for the default width (`docs/design.md`, Sidebar). It belongs to the app and not to a
/// window, and a launch restores it.
pub(crate) struct SidebarWidth(Option<u16>);

impl Global for SidebarWidth {}

/// The width of the preview beside the grid in every window, in characters, which a drag of its
/// left edge sets, or `None` for the default width (`docs/design.md`, Look). It belongs to the
/// app and not to a window, and a launch restores it.
pub(crate) struct PanelWidth(Option<u16>);

impl Global for PanelWidth {}

/// Why the last write to the config file failed. It lives apart from `Settings`, because a
/// window clears the line of a shell that didn't start when `Settings` changes, and a write
/// doesn't read the file.
pub(crate) struct WriteProblem(Option<String>);

impl Global for WriteProblem {}

/// Why the watch of the config file, or of a folder of its links, doesn't see changes. It
/// changes only right before a read of the file is applied, so the windows' observation of
/// `Settings` shows it.
struct WatchProblems(Vec<String>);

impl Global for WatchProblems {}

/// The last write to the config file, which the next write waits for.
struct LastWrite(Shared<Task<()>>);

impl Global for LastWrite {}

/// The path of the config file that the app reads, which "Open the config file" opens.
struct ConfigPath(PathBuf);

impl Global for ConfigPath {}

static DEFAULTS: LazyLock<Config> = LazyLock::new(|| Config::defaults(Platform::current()));

/// The last good settings, or the defaults before any file was read.
pub(crate) fn config(cx: &App) -> &Config {
    cx.try_global::<Settings>()
        .map_or(&DEFAULTS, |settings| &settings.config)
}

/// The change to `font.size`. It is 0 until a font size command or a launch sets it.
pub(crate) fn font_size_change(cx: &App) -> i32 {
    cx.try_global::<FontSizeChange>()
        .map_or(0, |change| change.0)
}

/// Sets the change to `font.size` and redraws every window.
pub(crate) fn set_font_size_change(change: i32, cx: &mut App) {
    if change != font_size_change(cx) {
        cx.set_global(FontSizeChange(change));
        cx.refresh_windows();
    }
}

/// The form that every diff opens in. It is unified until the switch or a launch sets it.
pub(crate) fn diff_form(cx: &App) -> DiffForm {
    cx.try_global::<DiffFormChoice>()
        .map_or_default(|choice| choice.0)
}

/// Sets the form that every diff opens in.
pub(crate) fn set_diff_form(form: DiffForm, cx: &mut App) {
    if form != diff_form(cx) {
        cx.set_global(DiffFormChoice(form));
    }
}

/// The place that every preview opens in. It is over the window until a move or a launch sets
/// it.
pub(crate) fn preview_place(cx: &App) -> Place {
    cx.try_global::<PreviewPlaceChoice>()
        .map_or_default(|choice| choice.0)
}

/// Sets the place that every preview opens in.
pub(crate) fn set_preview_place(place: Place, cx: &mut App) {
    if place != preview_place(cx) {
        cx.set_global(PreviewPlaceChoice(place));
    }
}

/// Makes the font size 1 pixel larger, unless it is at its limit.
pub(crate) fn increase_font_size(cx: &mut App) {
    let change = font_size::increase(config(cx).font_size, font_size_change(cx));
    set_font_size_change(change, cx);
}

/// Makes the font size 1 pixel smaller, unless it is at its limit.
pub(crate) fn decrease_font_size(cx: &mut App) {
    let change = font_size::decrease(config(cx).font_size, font_size_change(cx));
    set_font_size_change(change, cx);
}

/// Clears the change, so the font size is `font.size` again.
pub(crate) fn reset_font_size(cx: &mut App) {
    set_font_size_change(0, cx);
}

/// The sidebar's width in characters, or `None` for the default width.
pub(crate) fn sidebar_width(cx: &App) -> Option<u16> {
    cx.try_global::<SidebarWidth>().and_then(|width| width.0)
}

/// Sets the sidebar's width and redraws every window.
pub(crate) fn set_sidebar_width(width: Option<u16>, cx: &mut App) {
    if width != sidebar_width(cx) {
        cx.set_global(SidebarWidth(width));
        cx.refresh_windows();
    }
}

/// The width of the preview beside the grid in characters, or `None` for the default width.
pub(crate) fn panel_width(cx: &App) -> Option<u16> {
    cx.try_global::<PanelWidth>().and_then(|width| width.0)
}

/// Sets the width of the preview beside the grid and redraws every window.
pub(crate) fn set_panel_width(width: Option<u16>, cx: &mut App) {
    if width != panel_width(cx) {
        cx.set_global(PanelWidth(width));
        cx.refresh_windows();
    }
}

/// What is wrong with the config file, if anything.
pub(crate) fn problems(cx: &App) -> &[Problem] {
    cx.try_global::<Settings>()
        .map_or(&[], |settings| &settings.problems)
}

/// Takes the result of reading the config file. Good settings replace the old ones and
/// rebind the keys. A file with problems keeps the old settings and records the problems.
pub(crate) fn apply(result: Result<Config, ConfigError>, cx: &mut App) {
    let mut settings = match result {
        Ok(config) => {
            actions::bind_keys(&config, cx);
            Settings {
                config,
                problems: Vec::new(),
            }
        }
        Err(error) => {
            if !cx.has_global::<Settings>() {
                actions::bind_keys(&DEFAULTS, cx);
            }
            Settings {
                config: config(cx).clone(),
                problems: error.problems,
            }
        }
    };
    // GPUI draws a family that isn't installed with a proportional font.
    if cfg!(windows) {
        let installed = cx.text_system().all_font_names();
        settings.config = settings.config.with_installed_font(&installed);
        look::record_window_button_font_installed(&installed, cx);
    }
    let mode = settings.config.theme_mode;
    if mode != config(cx).theme_mode {
        look::force_appearance(mode, cx);
    }
    cx.set_global(settings);
    set_write_problem(None, cx);
    theme_trial::change(Change::ConfigRead, cx);
    cx.refresh_windows();
}

/// Writes the dotted `key`, such as `font.size`, with `value` into the config file off the main
/// thread, and leaves the rest of the file as it is. The reload of the file applies the value.
/// A write that fails changes nothing, and the problems box says why under the config file's
/// heading until a write succeeds or the file is read again.
pub(crate) fn write(key: &str, value: impl Into<toml_edit::Value>, cx: &mut App) {
    // `watch` names the path before the first window opens, so only a test without it has no
    // file to write.
    let Some(path) = config_path(cx).map(Path::to_path_buf) else {
        return;
    };
    let key = key.to_string();
    let value = value.into();
    let previous = cx.try_global::<LastWrite>().map(|last| last.0.clone());
    let write = cx.spawn(async move |cx| {
        // Each write reads the file that the one before it wrote, so the last value wins.
        if let Some(previous) = previous {
            previous.await;
        }
        let result = cx
            .background_spawn({
                let key = key.clone();
                async move { config::write(&path, &key, value) }
            })
            .await;
        let problem = result
            .err()
            .map(|error| format!("Ruta didn't write {key}: {error:#}"));
        cx.update(|cx| {
            // A theme that Enter in "Choose theme" kept shows until the file is read, which
            // a failed write doesn't start.
            if problem.is_some() {
                theme_trial::change(Change::WriteFailed, cx);
            }
            set_write_problem(problem, cx);
        });
    });
    cx.set_global(LastWrite(write.shared()));
}

/// Why the last write to the config file failed, or `None` when nothing failed.
pub(crate) fn write_problem(cx: &App) -> Option<&str> {
    cx.try_global::<WriteProblem>()?.0.as_deref()
}

/// Why the watch of the config file or of a folder of its links doesn't see changes, one line
/// for each.
pub(crate) fn watch_problems(cx: &App) -> &[String] {
    cx.try_global::<WatchProblems>()
        .map_or(&[], |problems| &problems.0)
}

/// Records why the watch of the config file doesn't see changes, which the problems box shows
/// under the config file's heading until a later follow of the links watches the folder.
fn set_watch_problems(problems: &[anyhow::Error], cx: &mut App) {
    let lines = problems
        .iter()
        .map(|problem| format!("Ruta doesn't see changes of the file: {problem:#}"))
        .collect();
    cx.set_global(WatchProblems(lines));
}

/// Records why a write to the config file failed, or clears it with `None`. Each failure
/// tells the observers, also when the last write failed the same way, because the palette's
/// stepper starts over after each.
fn set_write_problem(problem: Option<String>, cx: &mut App) {
    if problem.is_some() || problem.as_deref() != write_problem(cx) {
        cx.set_global(WriteProblem(problem));
    }
}

/// The path of the config file that the app reads, or `None` before `watch` names one.
pub(crate) fn config_path(cx: &App) -> Option<&Path> {
    cx.try_global::<ConfigPath>().map(|path| path.0.as_path())
}

/// Names the config file that the app reads.
pub(crate) fn set_config_path(path: PathBuf, cx: &mut App) {
    cx.set_global(ConfigPath(path));
}

/// Reads the config file at `path`, applies it and then runs `then`, so a launch opens its
/// windows with the file's settings. It reads the file again each time it changes. Each read
/// runs on the background executor, because disk work never runs on the main thread
/// (`docs/rust-standards.md`, "Ownership and speed").
pub fn watch(path: PathBuf, then: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    set_config_path(path.clone(), cx);
    cx.spawn(async move |cx| {
        // The watcher starts before the first read, so a change between the two isn't missed.
        let (mut watch, mut events, problems, first) = cx
            .background_spawn({
                let path = path.clone();
                async move {
                    let (watch, events, problems) = watch::ConfigWatch::start(&path);
                    (watch, events, problems, load(&path))
                }
            })
            .await;
        cx.update(|cx| {
            set_watch_problems(&problems, cx);
            apply(first, cx);
            then(cx);
        });
        while watch::next_change(
            &mut events,
            |event| watch.may_change(event),
            || cx.background_executor().timer(SETTLE),
        )
        .await
        {
            let path = path.clone();
            let (problems, result);
            // A change may point a link elsewhere, and the new target's folder needs its watch
            // before the read, so an edit right after it isn't missed.
            (watch, problems, result) = cx
                .background_spawn(async move {
                    let problems = watch.follow_links();
                    (watch, problems, load(&path))
                })
                .await;
            cx.update(|cx| {
                set_watch_problems(&problems, cx);
                apply(result, cx);
            });
        }
    })
    .detach();
}

/// Reads the config file at `path` with the defaults of the platform that the app runs on.
fn load(path: &Path) -> Result<Config, ConfigError> {
    config::load(path, Platform::current())
}
