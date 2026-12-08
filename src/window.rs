//! One Ruta window: its arrangement of terminals on the grid, and the commands on it. This
//! module is in the shell. All state of a window lives in `RutaWindow`, so a second window is a
//! second `RutaWindow`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    Action, AnyElement, AnyView, App, AsyncWindowContext, Bounds, Context, Div, Entity,
    EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton, MouseDownEvent,
    PathPromptOptions, Pixels, Render, SharedString, Subscription, Task, TitlebarOptions,
    WeakEntity, Window, WindowBounds, WindowId, WindowOptions, deferred, div, point, prelude::*,
    px, relative, size,
};

use crate::actions::{MinimizeWindow, Restart, WINDOW_CONTEXT, ZoomWindow, action};
use crate::arrangement::Arrangement;
use crate::closed_terminals::ClosedTerminals;
use crate::command::{Command, Platform};
use crate::file_search_view::FileSearchView;
use crate::grid::{Direction, Rect, Split, TerminalId};
use crate::keyboard::{self, FocusMove, Keyboard};
use crate::look::{
    self, CORNER_RADIUS, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, GAP, LIST_OVER_GRID_TOP,
    MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, PADDING, PADDING_BOTTOM, SHEET_MARGIN, VEIL_OPACITY,
    WINDOW_BUTTONS_X, WINDOW_BUTTONS_Y,
};
use crate::menu::Menu;
use crate::over_grid::{KeyboardAt, KeyboardTo, Opener, OverGrid, Transition};
use crate::palette::{self, Target};
use crate::palette_view::{PaletteEvent, PaletteView};
use crate::preview_view::PreviewView;
use crate::pty::Pty;
use crate::search_in_files_view::SearchInFilesView;
use crate::settings;
use crate::settings_view::SettingsView;
use crate::shell_host::FeedEvent;
use crate::shell_host::{RestoredShell, ShellId};
use crate::shell_program::{Shell, ShellKind};
use crate::status::EndedNotification;
use crate::status_poll::StatusPoll;
use crate::terminal_view::{TerminalEvent, TerminalView};
use crate::theme_picker_view::ThemePickerView;
use crate::theme_trial::{self, Change};
use crate::welcome_view::WelcomeView;
use notifications::NotifyingMark;

/// How a terminal that the app opens splits the focused terminal, such as the terminal of
/// "Open in editor".
const OPENED_SPLIT: Split = Split::LongerSide;

/// The heading in the problems box over the line that says why a new terminal's shell
/// couldn't start.
const SHELL_PROBLEM_HEADING: &str = "A new terminal didn't open:";

/// One window: its terminals, the sidebar and the lists and menus over the grid.
pub(crate) struct RutaWindow {
    arrangement: Arrangement,
    terminals: HashMap<TerminalId, Terminal>,
    /// The shell that a new terminal runs when the config file names none.
    shell: Shell,
    /// The box over the grid and the preview. Only `change_over_grid` changes them.
    over_grid: OverGrid<OpenBox, SubscribedView<PreviewView>>,
    drag: Option<crate::pointer::Drag>,
    /// Present while the sidebar's edge is dragged.
    sidebar_drag: Option<sidebar_edge::SidebarDrag>,
    sidebar: sidebar::WindowSidebar,
    /// The commands from `commands::plain_window_commands`.
    plain_commands: Vec<(Command, Box<dyn Action>)>,
    /// The title the window last gave the system, so that a render asks the system again only
    /// when the focused terminal's title changed.
    window_title: String,
    /// The terminal that this window opened for the install of an Update. A click on the
    /// update pill focuses it while it is open. A terminal with the same rename is not it,
    /// such as one the user renamed or one a launch restored (`docs/design.md`, Updates).
    install_terminal: Option<TerminalId>,
    /// What the status poll keeps from one round to the next.
    status_poll: StatusPoll,
    /// The terminals that the close command ended, which "Reopen closed terminal" brings
    /// back. A window keeps them in memory only (`docs/design.md`, Grid and terminals).
    closed_terminals: ClosedTerminals,
    /// Why the shell of the last new terminal couldn't start, until a shell starts or the
    /// config file changes.
    shell_problem: Option<String>,
    /// What the window shows as wrong, built when the settings or `shell_problem` change,
    /// because the window draws it on every frame.
    problems: Vec<Problems>,
    focus_handle: FocusHandle,
    _appearance: Subscription,
    _bounds: Subscription,
    _activation: Subscription,
    _settings: Subscription,
    /// Rebuilds `problems` when a read of Claude Code's settings file or a "Turn on" changes
    /// what the box says about the file.
    _claude_notifications: Subscription,
    /// Rebuilds `problems` when a write to the config file fails or a later one succeeds.
    _write_problem: Subscription,
    _status_timer: Task<()>,
}

/// A part of the problems box: a heading and the lines under it.
pub(crate) struct Problems {
    pub(crate) heading: SharedString,
    pub(crate) lines: Vec<SharedString>,
}

struct Terminal {
    view: Entity<TerminalView>,
    _subscriptions: [Subscription; 2],
}

/// How a terminal leaves the arrangement: `Arrangement::close` or `Arrangement::exit`.
type TakeOut = fn(&Arrangement, TerminalId) -> Option<Arrangement>;

/// What the window starts a new shell with. The config file adds the rest of its shell start
/// in `shell_host::spawn`.
struct NewShell<'a> {
    folder: &'a Path,
    shell: Shell,
    /// The restored text above the shell, and the Claude Code session it resumes.
    restored: RestoredShell,
}

/// A shell that runs, before a terminal shows it.
struct ShellToShow {
    pty: Pty,
    events: UnboundedReceiver<FeedEvent>,
    /// The program, for the terminal's first title and the reading of dropped paths.
    shell: Shell,
}

/// The palette, the file search, the search in files, the context menu, the rename field, the
/// settings sheet, "Choose theme" or the welcome while it is open. These are the boxes over the
/// grid that have the keyboard until they close, and `OverGrid` says when they open and close.
enum OpenBox {
    Palette(SubscribedView<PaletteView>),
    FileSearch(SubscribedView<FileSearchView>),
    SearchInFiles(SubscribedView<SearchInFilesView>),
    Menu(menu::OpenMenu),
    Rename(titles::Renaming),
    Settings(SubscribedView<SettingsView>),
    ThemePicker(SubscribedView<ThemePickerView>),
    Welcome(SubscribedView<WelcomeView>),
}

/// Where the window draws a box over the grid.
enum Drawn {
    /// Near the top of the window, as the palette is drawn.
    List(AnyView),
    /// In the middle of the grid over the veil, as the settings sheet is drawn.
    Sheet(AnyView),
    /// Where its kind draws it: the context menu at the pointer and the rename field in the
    /// title row.
    ByItsKind,
}

impl OpenBox {
    /// Where the box is drawn. "Choose theme" in the settings sheet's place, `in_place`, is
    /// drawn where the sheet was.
    fn drawn(&self, in_place: bool) -> Drawn {
        match self {
            OpenBox::Palette(subscribed) => Drawn::List(subscribed.view.clone().into()),
            OpenBox::FileSearch(subscribed) => Drawn::List(subscribed.view.clone().into()),
            OpenBox::SearchInFiles(subscribed) => Drawn::List(subscribed.view.clone().into()),
            OpenBox::Welcome(subscribed) => Drawn::List(subscribed.view.clone().into()),
            OpenBox::ThemePicker(subscribed) if in_place => {
                Drawn::Sheet(subscribed.view.clone().into())
            }
            OpenBox::ThemePicker(subscribed) => Drawn::List(subscribed.view.clone().into()),
            OpenBox::Settings(subscribed) => Drawn::Sheet(subscribed.view.clone().into()),
            OpenBox::Menu(_) | OpenBox::Rename(_) => Drawn::ByItsKind,
        }
    }

    /// The focus handle that gives the box the keyboard.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            OpenBox::Palette(subscribed) => subscribed.view.read(cx).focus_handle(cx),
            OpenBox::FileSearch(subscribed) => subscribed.view.read(cx).focus_handle(cx),
            OpenBox::SearchInFiles(subscribed) => subscribed.view.read(cx).focus_handle(cx),
            OpenBox::Menu(open) => open.focus_handle(cx),
            OpenBox::Rename(renaming) => renaming.focus_handle(cx),
            OpenBox::Settings(subscribed) => subscribed.view.read(cx).focus_handle(cx),
            OpenBox::ThemePicker(subscribed) => subscribed.view.read(cx).focus_handle(cx),
            OpenBox::Welcome(subscribed) => subscribed.view.read(cx).focus_handle(cx),
        }
    }
}

/// The view of the palette, the file search, the context menu or the preview while it is
/// open, with the window's subscription to its events. Dropping it ends the subscription.
struct SubscribedView<V> {
    view: Entity<V>,
    _events: Subscription,
}

impl RutaWindow {
    /// The options of a window at `bounds`, or centered on the screen.
    pub(crate) fn options(bounds: Option<Bounds<Pixels>>, cx: &App) -> WindowOptions {
        let bounds = bounds.unwrap_or_else(|| {
            let default_size = size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT));
            Bounds::centered(None, default_size, cx)
        });
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // The toolbar takes the place of the title bar on macOS, and the system's three
            // buttons sit at its left end.
            titlebar: Some(TitlebarOptions {
                title: Some(crate::APP_NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(WINDOW_BUTTONS_X), px(WINDOW_BUTTONS_Y))),
            }),
            window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
            // On Linux the desktop matches the window to the launcher entry `ruta.desktop`,
            // which install.sh writes, by this name. macOS ignores it.
            app_id: Some("ruta".into()),
            ..Default::default()
        }
    }

    /// A window whose first terminal runs `shell` in `folder`. Each terminal runs the shell of
    /// the config file at its start, or `shell` when the file names none.
    pub(crate) fn new(
        shell: Shell,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = settings::config(cx);
        let arrangement = Arrangement::new(config.grid);
        let mut this = RutaWindow::with_arrangement(shell, arrangement, window, cx);
        this.open_terminal(folder, window, cx);
        this
    }

    /// A window with no shells started yet.
    fn with_arrangement(
        shell: Shell,
        arrangement: Arrangement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        look::follow_appearance(window.appearance(), cx);
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            if look::follow_appearance(window.appearance(), cx) {
                cx.refresh_windows();
            }
        });
        let settings =
            cx.observe_global_in::<settings::Settings>(window, RutaWindow::follow_settings);
        let claude_notifications = cx
            .observe_global::<crate::claude_notifications::ClaudeNotifications>(
                RutaWindow::refresh_problems,
            );
        let write_problem =
            cx.observe_global::<settings::WriteProblem>(RutaWindow::refresh_problems);
        let status_timer = Self::poll_statuses(window, cx);
        saving::on_close(window, cx);
        let bounds = cx.observe_window_bounds(window, |_, _, cx| crate::windows::save_soon(cx));
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.refresh_menu_bar(window, cx);
            this.see_focused(window, cx);
        });
        // A window that closes closes its terminals, and their notifications go with them. The
        // release covers every way a window goes away, so the theme that its "Choose theme"
        // selected ends there.
        let window_id = window.window_handle().window_id();
        cx.on_release(move |this: &mut Self, cx| {
            this.dismiss_all(window_id, cx);
            theme_trial::change(Change::WindowGone(window_id), cx);
        })
        .detach();
        RutaWindow {
            problems: problems(&arrangement, None, cx),
            install_terminal: None,
            status_poll: StatusPoll::default(),
            closed_terminals: ClosedTerminals::default(),
            shell_problem: None,
            arrangement,
            terminals: HashMap::new(),
            shell,
            over_grid: OverGrid::default(),
            drag: None,
            sidebar_drag: None,
            sidebar: sidebar::WindowSidebar::new(window, cx),
            plain_commands: commands::plain_window_commands(),
            window_title: crate::APP_NAME.into(),
            focus_handle: cx.focus_handle(),
            _appearance: appearance,
            _bounds: bounds,
            _activation: activation,
            _settings: settings,
            _claude_notifications: claude_notifications,
            _write_problem: write_problem,
            _status_timer: status_timer,
        }
    }

    /// Runs `step` once per `interval` until it fails, which it does once the window has
    /// closed.
    fn every(
        interval: Duration,
        mut step: impl AsyncFnMut(&WeakEntity<Self>, &mut AsyncWindowContext) -> anyhow::Result<()>
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if step(&this, cx).await.is_err() {
                    break;
                }
            }
        })
    }

    /// The terminals on the grid, the minimized ones and the focus.
    #[cfg(test)]
    pub(crate) fn arrangement(&self) -> &Arrangement {
        &self.arrangement
    }

    /// Replaces the arrangement with the one that `change` returns, and says whether
    /// `change` returned one.
    fn change_arrangement(
        &mut self,
        change: impl FnOnce(&Arrangement) -> Option<Arrangement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(arrangement) = change(&self.arrangement) else {
            return false;
        };
        self.set_arrangement(arrangement, window, cx);
        true
    }

    /// Replaces the arrangement, and does what the change asks of the window outside it.
    /// Every change of the arrangement comes through here, so no handler has to remember
    /// the menu bar or the notifications.
    fn set_arrangement(
        &mut self,
        arrangement: Arrangement,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let before = std::mem::replace(&mut self.arrangement, arrangement);
        let effects = self.arrangement.effects_since(&before);
        if effects.minimized_titles_changed {
            self.refresh_menu_bar(window, cx);
        }
        let window_id = window.window_handle().window_id();
        for id in effects.dismissed {
            notifications::dismiss(window_id, id, NotifyingMark::Attention, cx);
        }
        for id in effects.dismissed_ended_notifications {
            notifications::dismiss(window_id, id, NotifyingMark::Ended, cx);
        }
        for (id, notification) in effects.posted_ended_notifications {
            let EndedNotification { title, body } = notification;
            notifications::post(window_id, id, NotifyingMark::Ended, title, body, cx);
        }
        // A drag saves once, when it ends.
        if effects.saves && self.drag.is_none() {
            crate::windows::save_soon(cx);
        }
        cx.notify();
    }

    /// The terminals that have a view, in the order of their ids.
    #[cfg(all(test, unix))]
    pub(crate) fn terminals_with_views(&self) -> Vec<TerminalId> {
        let mut ids: Vec<TerminalId> = self.terminals.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// The view of terminal `id`, on the grid or minimized.
    pub(crate) fn terminal(&self, id: TerminalId) -> Option<&Entity<TerminalView>> {
        self.terminals.get(&id).map(|terminal| &terminal.view)
    }

    /// The command palette, while it is open.
    #[cfg(all(test, unix))]
    fn palette(&self) -> Option<&Entity<PaletteView>> {
        let OpenBox::Palette(subscribed) = self.over_grid.open_box()? else {
            return None;
        };
        Some(&subscribed.view)
    }

    /// The lines of the problems that this window shows.
    #[cfg(all(test, unix))]
    fn problem_lines(&self) -> Vec<String> {
        self.problems
            .iter()
            .flat_map(|problems| problems.lines.iter().map(ToString::to_string))
            .collect()
    }

    /// The headings of the problems box, in the order it shows them.
    #[cfg(all(test, unix))]
    fn problem_headings(&self) -> Vec<String> {
        self.problems
            .iter()
            .map(|problems| problems.heading.to_string())
            .collect()
    }

    /// Whether any terminal of this window has a command in the foreground.
    pub(crate) fn has_running_command(&self, cx: &App) -> bool {
        self.running_commands(cx) > 0
    }

    /// How many terminals of this window have a command in the foreground.
    pub(crate) fn running_commands(&self, cx: &App) -> usize {
        let shells: Vec<_> = self
            .terminals
            .values()
            .map(|terminal| terminal.view.read(cx).pty().probed_shell())
            .collect();
        crate::process_probe::running_commands(&shells)
    }

    /// Leaves the shells of every terminal running in the shell host, so the window can close
    /// without ending them (`docs/design.md`, Windows and quitting).
    pub(crate) fn detach_terminals(&self, cx: &App) {
        for terminal in self.terminals.values() {
            terminal.view.read(cx).pty().detach();
        }
    }

    fn open_terminal(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TerminalId> {
        self.split_terminal(OPENED_SPLIT, folder, None, window, cx)
    }

    /// Whether the focused terminal is big enough for `open_terminal` to split it.
    fn has_room_to_open_terminal(&self) -> bool {
        self.arrangement.split(OPENED_SPLIT).is_ok()
    }

    /// Adds a terminal that splits the focused one, and runs `shell` in it, or the shell that
    /// `shell_to_run` picks when `shell` is `None`.
    fn split_terminal(
        &mut self,
        split: Split,
        folder: &Path,
        shell: Option<&Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TerminalId> {
        let (placed, id) = self.arrangement.split(split).ok()?;
        let start = NewShell {
            folder,
            shell: self.shell_to_run(shell, cx),
            restored: RestoredShell::default(),
        };
        self.open_placed(&placed, id, start, None, window, cx)
            .then_some(id)
    }

    /// Starts the shell of `start` and shows it in terminal `id`, which `placed` has placed,
    /// with `name` as its rename. The new terminal takes the keyboard. Says whether the shell
    /// started.
    fn open_placed(
        &mut self,
        placed: &Arrangement,
        id: TerminalId,
        start: NewShell,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let started = self.start_shell(start, cx);
        let opened = started.is_some();
        if let Some(started) = started {
            self.add_terminal(placed, id, started, name, window, cx);
        }
        // The config file's terminal opens after a task, so a box may have opened in the
        // meantime, and it closes rather than stay drawn without the keyboard.
        self.change_over_grid(Transition::TerminalTakesKeyboard, window, cx);
        opened
    }

    /// Starts the shell of `start`, below its restored text. A Claude Code session that the
    /// restored shell names is resumed in the new shell, with a line typed as the user would
    /// type it, so that it shows in the shell's history (`docs/design.md`, Windows and
    /// quitting). When the shell can't start, the problems box says why, and the window's
    /// terminals stay as they were because none of them has changed yet.
    fn start_shell(&mut self, start: NewShell, cx: &mut Context<Self>) -> Option<ShellToShow> {
        let NewShell {
            folder,
            shell,
            restored,
        } = start;
        let (pty, events) = match shell_host::spawn(&shell, folder, &restored.restored_text, cx) {
            Ok(spawned) => spawned,
            Err(error) => {
                let problem = format!(
                    "{} can't start in {}: {error:#}",
                    shell.program,
                    folder.display()
                );
                self.set_shell_problem(Some(problem), cx);
                return None;
            }
        };
        self.set_shell_problem(None, cx);
        // The shell has started, and it reads the line once it shows its prompt.
        if let Some(session) = &restored.claude_session {
            pty.write(
                crate::claude_session::resume_line(session, Platform::current()).into_bytes(),
            );
        }
        Some(ShellToShow { pty, events, shell })
    }

    /// `hosted`, a shell that runs in the shell host, or `None` when it ended since the launch
    /// listed it. The title and the reading of dropped paths come from the shell a new
    /// terminal runs, because the shell host doesn't say which program it started.
    fn attach_shell(&self, hosted: ShellId, saved_folder: &Path, cx: &App) -> Option<ShellToShow> {
        let (pty, events) = shell_host::attach(hosted, saved_folder, cx)?;
        let shell = self.shell_to_run(None, cx);
        Some(ShellToShow { pty, events, shell })
    }

    /// `shell`, else the config file's shell, else the window's.
    fn shell_to_run(&self, shell: Option<&Shell>, cx: &App) -> Shell {
        shell
            .or(settings::config(cx).shell.as_ref())
            .unwrap_or(&self.shell)
            .clone()
    }

    /// Shows `started` in terminal `id` of `placed`, with `name` as its rename. The view and
    /// the arrangement with the started terminal come in together, and this is the only place
    /// where a terminal gets a view, so the two records always name the same terminals.
    fn add_terminal(
        &mut self,
        placed: &Arrangement,
        id: TerminalId,
        started: ShellToShow,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ShellToShow { pty, events, shell } = started;
        let Some(arrangement) = placed.started(id, shell.name(), name) else {
            // Every caller placed `id`. A shell that no terminal shows would run unseen, so
            // it ends.
            pty.hang_up();
            return;
        };
        let shell_kind = ShellKind::of_program(&shell.program);
        let view = cx.new(|cx| TerminalView::new(pty, shell_kind, events, window, cx));
        let focus_handle = view.read(cx).focus_handle(cx);
        let subscriptions = [
            cx.subscribe_in(
                &view,
                window,
                move |this, _, event, window, cx| match event {
                    TerminalEvent::Exited => {
                        this.remove_terminal(id, Arrangement::exit, window, cx);
                    }
                    TerminalEvent::AskedForAttention(text) => {
                        this.ring(id, text.as_ref(), window, cx);
                    }
                    TerminalEvent::Title(title) => {
                        this.change_arrangement(
                            |arrangement| arrangement.set_program_title(id, title.as_deref()),
                            window,
                            cx,
                        );
                    }
                    TerminalEvent::OpenFile { path, position } => {
                        let target = crate::sidebar::Target::File(path.clone());
                        this.open_preview(target, *position, Opener::Terminal, window, cx);
                    }
                    TerminalEvent::OpenMenu {
                        position,
                        selection,
                        link,
                    } => {
                        let menu = Menu::for_text(
                            *selection,
                            link.clone(),
                            settings::config(cx),
                            Platform::current(),
                        );
                        this.open_terminal_menu(id, menu, *position, window, cx);
                    }
                },
            ),
            // A click moves the keyboard to a terminal or its search row, and the arrangement
            // follows it.
            cx.on_focus_in(&focus_handle, window, move |this, window, cx| {
                this.change_arrangement(|arrangement| arrangement.focus(id), window, cx);
                this.see_focused(window, cx);
                cx.notify();
            }),
        ];
        self.terminals.insert(
            id,
            Terminal {
                view,
                _subscriptions: subscriptions,
            },
        );
        self.set_arrangement(arrangement, window, cx);
    }

    /// Takes terminal `id` out of the window. `take_out` is `Arrangement::close` for a close
    /// the user asked for, or `Arrangement::exit` for a shell that exited, which differ in
    /// whether a zoom stays.
    fn remove_terminal(
        &mut self,
        id: TerminalId,
        take_out: TakeOut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.take_out_terminal(id, take_out, window, cx);
        if self.arrangement.is_empty() {
            window.remove_window();
            return;
        }
        self.change_over_grid(Transition::TerminalLeaves, window, cx);
        self.follow_focus(window, cx);
    }

    /// Takes terminal `id` out of the arrangement with `take_out` and drops its view. This is
    /// the only place where a terminal loses its view, so the two records always name the same
    /// terminals.
    fn take_out_terminal(
        &mut self,
        id: TerminalId,
        take_out: TakeOut,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let arrangement = take_out(&self.arrangement, id);
        let terminal = self.terminals.remove(&id);
        if let Some(arrangement) = arrangement {
            self.set_arrangement(arrangement, window, cx);
        }
        if let Some(terminal) = terminal {
            // The last painted frame keeps the view alive until the next frame, so the PTY
            // would only drop then.
            terminal.view.read(cx).pty().hang_up();
        }
    }

    /// Gives the keyboard to the terminal the arrangement has focused.
    fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.arrangement.focused().and_then(|id| self.terminal(id));
        match focused {
            Some(view) => view.read(cx).keyboard_handle(cx).focus(window, cx),
            None => self.focus_handle.focus(window, cx),
        }
        self.follow_focus(window, cx);
    }

    /// Does what a change of the focused terminal asks of the window besides the keyboard: the
    /// attention mark goes, and the sidebar follows the terminal's folder.
    fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.see_focused(window, cx);
        self.follow_focused_folder(cx);
        cx.notify();
    }

    /// Focuses terminal `id` and gives it the keyboard, as a press on its title does.
    fn focus_on(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        if self.change_arrangement(|arrangement| arrangement.focus(id), window, cx) {
            self.focus_terminal(window, cx);
        }
    }

    /// Changes the grid size when the config file asks for another. When the terminals don't
    /// fit, the grid keeps its size and `problems` says why.
    fn follow_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = settings::config(cx).grid;
        self.change_arrangement(
            |arrangement| arrangement.set_grid_size(size).ok(),
            window,
            cx,
        );
        // Only a read of the config file sets `Settings`, and the font size commands set a
        // global of their own, so the shell's line goes when the config file changes and stays
        // through a change of the font size (`docs/design.md`, Terminal features).
        self.shell_problem = None;
        self.problems = problems(&self.arrangement, None, cx);
        cx.notify();
    }

    /// Reads the problems again from the globals that hold them.
    fn refresh_problems(&mut self, cx: &mut Context<Self>) {
        self.problems = problems(&self.arrangement, self.shell_problem.as_deref(), cx);
        cx.notify();
    }

    /// Shows `problem` as the reason a shell couldn't start, or clears it with `None`.
    fn set_shell_problem(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        if self.shell_problem == problem {
            return;
        }
        self.problems = problems(&self.arrangement, problem.as_deref(), cx);
        self.shell_problem = problem;
        cx.notify();
    }

    /// Shows the app's name and version in a dialog with one answer, with a line that names
    /// the Update when there is one.
    fn about(window: &mut Window, cx: &mut App) {
        let detail = crate::update::about(crate::VERSION, crate::updates::update(cx));
        let answer = window.prompt(
            gpui::PromptLevel::Info,
            crate::APP_NAME,
            Some(&detail),
            &["OK"],
            cx,
        );
        // The dialog has one answer, so which one came back doesn't matter.
        cx.spawn(async move |_| {
            let _ = answer.await;
        })
        .detach();
    }

    /// Opens the config file in the editor in a new terminal in the file's folder. The app
    /// makes the folder so that the editor can save the file, and writes nothing into the file
    /// (`docs/design.md`, Config).
    pub(super) fn open_config(window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = settings::config_path(cx).map(Path::to_path_buf) else {
            return;
        };
        let made = cx.background_executor().spawn({
            let path = path.clone();
            async move { crate::config::make_folder(&path).map(|_| ()) }
        });
        cx.spawn_in(window, async move |this, cx| {
            // A shell can't start in a folder that doesn't exist, so without the folder the
            // editor starts in the home folder, and says why it can't save when the user tries.
            let start = match made.await {
                Ok(()) => None,
                Err(error) => {
                    eprintln!("ruta: {error:#}");
                    Some(home_folder())
                }
            };
            // The window may have closed in the meantime, and then there is nothing to open.
            let _ = this.update_in(cx, |this, window, cx| {
                this.open_in_editor_from(start.as_deref(), &path, None, window, cx);
            });
        })
        .detach();
    }

    /// Lists this window's minimized terminals in the menu bar while the window is active.
    pub(super) fn refresh_menu_bar(&self, window: &Window, cx: &mut App) {
        if window.is_window_active() {
            let titles = self
                .arrangement
                .minimized_terminals()
                .into_iter()
                .map(|terminal| terminal.title)
                .collect();
            crate::menu_bar::set_minimized(titles, cx);
        }
    }

    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let minimized = self.arrangement.minimized_terminals();
        let entries = palette::entries(
            settings::config(cx),
            Platform::current(),
            &minimized,
            crate::updates::offer(cx),
            crate::claude_notifications::is_offered(cx),
        );
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let view = cx.new(|cx| PaletteView::new(entries, window, cx));
            OpenBox::Palette(Self::open_subscribed_view(
                view,
                window,
                cx,
                |this, event: &PaletteEvent, window, cx| {
                    this.close_box(window, cx);
                    if let PaletteEvent::Run(target) = event {
                        this.run(*target, window, cx);
                    }
                },
            ))
        });
    }

    /// Subscribes to the events of `view` with `on_event`. The caller draws the view and gives
    /// it the keyboard.
    fn open_subscribed_view<V, E>(
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_event: impl Fn(&mut Self, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> SubscribedView<V>
    where
        V: EventEmitter<E>,
        E: 'static,
    {
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            on_event(this, event, window, cx);
        });
        SubscribedView {
            view,
            _events: events,
        }
    }

    /// Opens the box that `build` makes, through `open`: `Transition::OpenBox`, or
    /// `Transition::OpenBoxInPlace` for a box that takes the open box's place. Where the
    /// keyboard is comes first, because a box may take the keyboard as it is built.
    fn open_box(
        &mut self,
        open: fn(OpenBox) -> Transition<OpenBox, SubscribedView<PreviewView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<Self>) -> OpenBox,
    ) {
        let at = self.keyboard_at(window, cx);
        let new_box = build(window, cx);
        self.apply_over_grid(open(new_box), at, window, cx);
    }

    /// Closes the box over the grid as Esc does, and gives the keyboard back to where it was
    /// when the box opened.
    fn close_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::CloseBox, window, cx);
    }

    /// Closes the box over the grid for a click beside it.
    fn click_outside_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::ClickOutside, window, cx);
    }

    /// Changes what is drawn over the grid as `transition` says.
    fn change_over_grid(
        &mut self,
        transition: Transition<OpenBox, SubscribedView<PreviewView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.keyboard_at(window, cx);
        self.apply_over_grid(transition, at, window, cx);
    }

    /// Changes what is drawn over the grid as `transition` with the keyboard `at` says, undoes
    /// what each closed box showed outside it, and gives the keyboard where `OverGrid` says.
    fn apply_over_grid(
        &mut self,
        transition: Transition<OpenBox, SubscribedView<PreviewView>>,
        at: KeyboardAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (over_grid, outcome) = std::mem::take(&mut self.over_grid).apply(transition, at);
        self.over_grid = over_grid;
        let window_id = window.window_handle().window_id();
        for closed in &outcome.closed {
            Self::closed(closed, window_id, cx);
        }
        match outcome.keyboard {
            KeyboardTo::Stay => {}
            KeyboardTo::Box => {
                if let Some(open) = self.over_grid.open_box() {
                    open.focus_handle(cx).focus(window, cx);
                }
            }
            KeyboardTo::Terminal => self.focus_terminal(window, cx),
            KeyboardTo::Sidebar => self.focus_sidebar(window, cx),
            KeyboardTo::SidebarSelecting => self.sidebar_takes_keyboard(window, cx),
            KeyboardTo::Preview => {
                if let Some(preview) = self.preview() {
                    preview.read(cx).keyboard_handle(cx).focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Where the keyboard is outside the boxes over the grid, and whether the sidebar is shown.
    fn keyboard_at(&self, window: &Window, cx: &Context<Self>) -> KeyboardAt {
        let keyboard = if self.preview_has_keyboard(window, cx) {
            Keyboard::Preview
        } else if self.sidebar_has_keyboard(window, cx) {
            Keyboard::Sidebar
        } else {
            Keyboard::Grid
        };
        KeyboardAt {
            keyboard,
            sidebar_shown: self.sidebar_state(cx).shown,
        }
    }

    /// The part of the window that has the keyboard. While a box over the grid has it, this is
    /// the part the box opened from, where the keyboard goes back when the box closes.
    pub(super) fn keyboard(&self, window: &Window, cx: &Context<Self>) -> Keyboard {
        self.over_grid
            .keyboard(self.keyboard_at(window, cx).keyboard)
    }

    /// Undoes what `open` in the window `window_id` showed outside its box: "Choose theme"
    /// shows the theme that is selected in it.
    fn closed(open: &OpenBox, window_id: WindowId, cx: &mut App) {
        if let OpenBox::ThemePicker(_) = open {
            theme_trial::change(Change::PickerClosed(window_id), cx);
        }
    }

    /// Runs an entry of the palette from where the keyboard returned when the palette closed,
    /// so that a command reaches the same handler as its key would there: the terminal's, the
    /// sidebar's, the preview's, the window's or the app's. A click on the update pill runs its
    /// offer here too.
    fn run(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Command(command) => window.dispatch_action(action(command), cx),
            Target::Minimized(id) => self.restore(id, window, cx),
            Target::InstallUpdate => self.install_update(window, cx),
            Target::OpenReleaseNotes => Self::open_release_notes(cx),
            Target::Restart => window.dispatch_action(Box::new(Restart), cx),
            Target::TurnOnClaudeNotifications => crate::claude_notifications::ask(window, cx),
        }
    }

    fn focused_view(&self) -> Option<&Entity<TerminalView>> {
        self.terminal(self.arrangement.focused()?)
    }

    /// The folder of the focused terminal's foreground process, or on Windows the folder its
    /// shell last reported (ADR 0005). A new terminal or a new window starts there.
    pub(crate) fn focused_folder(&self, cx: &App) -> Option<PathBuf> {
        self.focused_view()?.read(cx).pty().folder()
    }

    /// Adds a terminal that splits the focused one and runs the shell in its folder.
    pub(super) fn split_focused(
        &mut self,
        split: Split,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self.focused_folder(cx).unwrap_or_else(home_folder);
        self.split_terminal(split, &folder, None, window, cx);
    }

    /// Adds a terminal that splits the focused one as "New terminal" does, and runs the shell
    /// in `folder`. The preview closes first, as before "New terminal".
    pub(super) fn new_terminal_in(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_preview(window, cx);
        self.split_terminal(Split::LongerSide, folder, None, window, cx);
    }

    /// Asks for a folder with the system's dialog, and opens a terminal there as
    /// `new_terminal_in` does. A cancelled dialog opens nothing, and a dialog that fails says
    /// why in the problems box.
    pub(super) fn new_terminal_in_chosen_folder(window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let folder = match answer.await {
                Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
                Ok(Err(error)) => {
                    let problem = format!("The folder dialog didn't open: {error:#}");
                    // The window may have closed in the meantime, and then no one sees it.
                    let _ = this.update(cx, |this, cx| this.set_shell_problem(Some(problem), cx));
                    None
                }
                // The platform dropped the dialog without an answer, which a cancel means too.
                Err(_) => None,
            };
            let Some(folder) = folder else {
                return;
            };
            // The window may have closed in the meantime, and then there is nothing to open.
            let _ = this.update_in(cx, |this, window, cx| {
                this.new_terminal_in(&folder, window, cx);
            });
        })
        .detach();
    }

    /// Closes the focused terminal, after asking when a command runs in it.
    pub(super) fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.arrangement.focused() {
            self.close_with_confirmation(id, window, cx);
        }
    }

    /// Moves the keyboard as the focus key towards `direction` does.
    pub(super) fn focus_towards(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keyboard = self.keyboard(window, cx);
        let shown = self.sidebar_state(cx).shown;
        match keyboard::focus_towards(keyboard, direction, &self.arrangement, shown) {
            FocusMove::Stay => {}
            FocusMove::FocusedTerminal => self.focus_terminal(window, cx),
            FocusMove::Terminal(arrangement) => {
                self.set_arrangement(arrangement, window, cx);
                self.focus_terminal(window, cx);
            }
            FocusMove::Sidebar => self.focus_sidebar(window, cx),
        }
    }

    /// Draws the focused terminal over the whole grid, or ends that, and gives it the keyboard.
    pub(super) fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A zoom hides the edges and the other titles, so a drag that started before it has
        // nothing left to move.
        self.drag = None;
        if self.change_arrangement(Arrangement::toggle_zoom, window, cx) {
            self.focus_terminal(window, cx);
        }
    }

    fn render_terminal(&self, id: TerminalId, rect: Rect, cx: &Context<Self>) -> AnyElement {
        let theme = look::theme(cx);
        let focused = self.arrangement.focused() == Some(id);
        let view = self
            .terminals
            .get(&id)
            .map(|terminal| terminal.view.clone());
        let columns = f32::from(self.arrangement.grid().columns());
        let rows = f32::from(self.arrangement.grid().rows());
        div()
            .absolute()
            .left(relative(f32::from(rect.x) / columns))
            .top(relative(f32::from(rect.y) / rows))
            .w(relative(f32::from(rect.width) / columns))
            .h(relative(f32::from(rect.height) / rows))
            .p(px(GAP))
            .child(
                div()
                    .relative()
                    .size_full()
                    .bg(look::hsla(theme.terminal(focused)))
                    .rounded(px(CORNER_RADIUS))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(Self::title_handle(
                        id,
                        self.render_title_row(id, focused, cx),
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .px(px(PADDING))
                            .pb(px(PADDING_BOTTOM))
                            .children(view),
                    )
                    .map(|terminal| self.mark_drop_target(id, terminal, cx))
                    .map(|terminal| Self::take_drops(id, terminal, cx)),
            )
            .into_any_element()
    }

    /// The palette, the file search, the search in files or the welcome near the top of the
    /// window, over the grid. A click beside it closes it.
    fn render_list_over_grid(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let Drawn::List(view) = self.drawn_box()? else {
            return None;
        };
        Some(deferred(
            Self::backdrop(
                div().child(view),
                &[MouseButton::Left],
                Self::click_outside_box,
                cx,
            )
            .flex()
            .justify_center()
            .pt(px(look::toolbar_height(cx) + LIST_OVER_GRID_TOP)),
        ))
    }

    /// Where the open box over the grid is drawn.
    fn drawn_box(&self) -> Option<Drawn> {
        let open = self.over_grid.open_box()?;
        Some(open.drawn(self.over_grid.is_in_place()))
    }

    /// A layer over the whole window with `content` on it. A press of one of `buttons` beside
    /// the content runs `close`, and a press on the content stays there.
    fn backdrop(
        content: Div,
        buttons: &[MouseButton],
        close: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        Self::closing_layer(buttons, close, cx).child(keeps_presses(content, buttons))
    }

    /// The veil over the grid behind a sheet, the preview's or the settings sheet's, with the
    /// sheet's margin. A press of one of `buttons` on it runs `close`.
    fn veil(
        buttons: &[MouseButton],
        close: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        let veil = look::hsla(look::theme(cx).window_background).opacity(VEIL_OPACITY);
        Self::closing_layer(buttons, close, cx)
            .bg(veil)
            .p(px(SHEET_MARGIN))
    }

    /// A layer over the whole window where a press of one of `buttons` runs `close`. Content
    /// on it keeps its own presses through `keeps_presses`.
    fn closing_layer(
        buttons: &[MouseButton],
        close: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        buttons
            .iter()
            .fold(div().absolute().inset_0().occlude(), |backdrop, &button| {
                backdrop.on_mouse_down(
                    button,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        close(this, window, cx);
                    }),
                )
            })
    }

    /// The problems with the config file and the shell, over the bottom of the grid until
    /// they are fixed.
    fn render_problems(&self, cx: &App) -> Option<impl IntoElement> {
        if self.problems.is_empty() {
            return None;
        }
        let red = look::theme(cx).red();
        Some(
            look::problems_box(cx)
                .absolute()
                .left(px(GAP))
                .right(px(GAP))
                .bottom(px(GAP))
                .px(px(PADDING))
                .py(px(PADDING_BOTTOM))
                .children(self.problems.iter().flat_map(|problems| {
                    let heading = div()
                        .text_color(look::hsla(red))
                        .child(problems.heading.clone());
                    std::iter::once(heading)
                        .chain(problems.lines.iter().map(|line| div().child(line.clone())))
                })),
        )
    }
}

/// What a window with `arrangement` shows as wrong. The config file's problems, why the grid
/// kept its size and why a write to the file failed come under a heading that names the file,
/// why a shell couldn't start under its own, and why Claude Code's notifications didn't turn on under a
/// heading that names Claude Code's settings file. No parts means nothing is wrong.
fn problems(arrangement: &Arrangement, shell_problem: Option<&str>, cx: &App) -> Vec<Problems> {
    let config_lines: Vec<SharedString> = settings::problems(cx)
        .iter()
        .cloned()
        .chain(arrangement.grid_problem(settings::config(cx).grid))
        .chain(settings::write_problem(cx).map(str::to_string))
        .map(SharedString::from)
        .collect();
    let config = (!config_lines.is_empty()).then(|| {
        // `settings::watch` names the path before its first read, so only a window that runs
        // without it, as in a test, has no path to show.
        let file = settings::config_path(cx).map_or_else(
            || "The config file".to_string(),
            |path| path.display().to_string(),
        );
        Problems {
            heading: format!("{file} has a problem, so the last good settings stay:").into(),
            lines: config_lines,
        }
    });
    let shell = shell_problem.map(|problem| Problems {
        heading: SHELL_PROBLEM_HEADING.into(),
        lines: vec![problem.to_string().into()],
    });
    config
        .into_iter()
        .chain(shell)
        .chain(crate::claude_notifications::problems(cx))
        .collect()
}

impl Focusable for RutaWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for RutaWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_window_title(window);
        let theme = look::theme(cx);
        let sidebar_shown = self.sidebar_state(cx).shown;
        let terminals: Vec<AnyElement> = self
            .arrangement
            .shown()
            .map(|(id, rect)| self.render_terminal(id, rect, cx))
            .collect();
        let can_drag = self.arrangement.can_drag();
        let (sidebar_width, labels_width) = self.sidebar_widths(window, cx);
        div()
            .size_full()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus_handle)
            .map(|root| self.on_commands(root, cx))
            // The menu bar's own items, which no key runs.
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &ZoomWindow, window, _| window.zoom_window()))
            .bg(look::hsla(theme.window_background))
            .map(|root| look::root_text(root, cx))
            .flex()
            .flex_col()
            .child(self.render_toolbar(labels_width, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .children(self.render_sidebar(sidebar_width, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pr(px(GAP))
                            .pb(px(GAP))
                            // The sidebar's own padding separates it from the grid.
                            .when(!sidebar_shown, |column| column.pl(px(GAP)))
                            .child(
                                div()
                                    .debug_selector(|| "grid".into())
                                    .relative()
                                    .size_full()
                                    .when(can_drag, |grid| grid.child(self.render_drag_layer(cx)))
                                    .children(terminals)
                                    .children(self.render_preview(cx))
                                    .children(self.render_settings_sheet(cx))
                                    .children(self.render_problems(cx)),
                            ),
                    )
                    // A key may hide the sidebar during a drag of its edge, and the edge's
                    // release still ends the drag.
                    .when(sidebar_shown || self.sidebar_drag.is_some(), |row| {
                        row.child(self.render_sidebar_edge(sidebar_width, cx))
                    }),
            )
            .children(self.render_list_over_grid(cx))
            .children(self.render_menu(window, cx))
    }
}

/// `content` with a press of one of `buttons` stopped there, so that it doesn't reach the
/// layer under it.
fn keeps_presses(content: Div, buttons: &[MouseButton]) -> Div {
    buttons.iter().fold(content, |content, &button| {
        content.on_mouse_down(button, |_, _, cx| cx.stop_propagation())
    })
}

/// The editor command that "Open in editor" runs when the config file names none, with the
/// `EDITOR` of the app.
fn default_editor() -> String {
    let environment = std::env::var("EDITOR").ok();
    crate::editor::default_editor(Platform::current(), environment.as_deref()).to_string()
}

/// The home folder from `HOME`, or from `USERPROFILE` on Windows. It is `/` when the variable
/// is not set.
pub(crate) fn home_folder() -> PathBuf {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(variable).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

mod attention;
mod claude_session;
mod closing;
mod commands;
mod file_search;
mod menu;
mod minimized;
mod mouse;
mod notifications;
mod search_in_files;
mod settings_sheet;
mod sidebar;
mod sidebar_edge;
mod status_poll;
mod theme_picker;
mod titles;
mod toolbar;
mod updates;
mod welcome;
mod window_buttons;
pub(crate) use claude_session::find_claude_sessions;
#[cfg(all(test, unix))]
pub(crate) use claude_session::set_claude_sessions_folder;
pub(crate) use notifications::start_notifications;
#[cfg(test)]
pub(crate) use sidebar_edge::tests::drag_sidebar_edge;
#[cfg(all(test, unix))]
pub(crate) use status_poll::STATUS_INTERVAL;

mod saving;
mod shell_host;
#[cfg(all(test, unix))]
pub(crate) use shell_host::keep_restored_shells;
pub(crate) use shell_host::{
    connect_to_shell_host, disconnect_from_shell_host, end_all_shells,
    end_shell_host_of_other_version, hand_over, other_version_shells, read_terminal_files,
    remove_left_over_terminal_files, running_commands, running_shells, set_terminals_folder,
    shell_count, shell_host_id, window_requests,
};
#[cfg(test)]
pub(crate) use shell_host::{connect_to_test_shell_host, connect_to_test_shell_host_at};

// The window tests type POSIX commands into `/bin/sh`, and the screenshot tests need a text
// system that GPUI makes public on macOS and Linux only.
#[cfg(all(test, unix))]
mod tests;
