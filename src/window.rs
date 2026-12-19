//! One Ruta window: its arrangement of terminals on the grid, and the commands on it. This
//! module is in the shell. All state of a window lives in `RutaWindow`, so a second window is a
//! second `RutaWindow`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{
    Action, AnyElement, App, BackgroundExecutor, Bounds, Context, Div, Edges, Entity, FocusHandle,
    Focusable, IntoElement, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Render,
    SharedString, StyleRefinement, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowOptions, deferred, div, prelude::*, px, relative, size,
};

use crate::actions::{MinimizeWindow, Restart, WINDOW_CONTEXT, ZoomWindow, action};
use crate::arrangement::Arrangement;
use crate::character_cells::CharacterCellSize;
use crate::closed_terminals::ClosedTerminals;
use crate::command::{Command, PathInView, Platform};
use crate::grid::{CellShape, Direction, Rect, Split, TerminalId};
use crate::keyboard::{self, FocusMove};
use crate::look::{
    self, BOX_SPACING, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, GAP, MIN_WINDOW_HEIGHT,
    MIN_WINDOW_WIDTH, PADDING, PALETTE_WIDTH, SHEET_MARGIN, TERMINAL_CORNER,
};
use crate::menu::Menu;
use crate::over_grid::{Opener, OverGrid, Transition};
use crate::palette::{self, Palette, Scope, Target};
use crate::palette_view::{PaletteEvent, PaletteView};
use crate::pointer::Area;
use crate::preview::{PanelRoom, Place};
use crate::preview_view::PreviewView;
use crate::pty::Pty;
use crate::settings;
use crate::settings_scope::{Defaults, SettingsScope};
use crate::shell_host::FeedEvent;
use crate::shell_host::{ListedShell, RestoredShell};
use crate::shell_host_connection;
use crate::shell_integration::CommandReport;
use crate::shell_program::{Shell, ShellKind};
use crate::status::EndedNotification;
use crate::status_poll::{STATUS_INTERVAL, StatusPoll, Wait};
use crate::terminal_size::Size;
use crate::terminal_view::{INITIAL_SIZE, TerminalEvent, TerminalView};
use crate::theme_trial::{self, Change};
use crate::toolbar::{Across, PaletteRoom};
use edges::Edge;
use notifications::NotifyingMark;
use over_grid::{Drawn, OpenBox, SubscribedView};
use sidebar::FOLDER_INTERVAL;

/// The heading in the problems box over the line that says why a new terminal's shell
/// couldn't start.
const SHELL_PROBLEM_HEADING: &str = "A new terminal didn't open:";

/// One window: its terminals, the sidebar and the lists and menus over the window.
pub(crate) struct RutaWindow {
    arrangement: Arrangement,
    terminals: HashMap<TerminalId, Terminal>,
    /// The shell that a new terminal runs when the config file names none.
    shell: Shell,
    /// The box over the window and the preview. Only `change_over_grid` changes them.
    over_grid: OverGrid<OpenBox, SubscribedView<PreviewView>>,
    drag: Option<crate::pointer::Drag>,
    /// Present while the sidebar's edge or the preview's edge beside the grid is dragged.
    edge_drag: Option<edges::EdgeDrag>,
    sidebar: sidebar::WindowSidebar,
    /// The commands from `commands::plain_window_commands`.
    plain_commands: Vec<(Command, Box<dyn Action>)>,
    /// The title the window last gave the system, so that a render asks the system again only
    /// when the focused terminal's title changed.
    window_title: String,
    /// The minimized terminals' titles as the Shelf shows them.
    shown_titles: minimized::ShownTitles,
    /// Whether the keys bar shows, and why.
    keys_bar: crate::keys_bar::KeysBar,
    /// The click count of a press on the Palette field or the Shelf whose command palette
    /// hasn't opened yet. The command that it dispatches opens the palette later.
    press_opening_palette: Option<usize>,
    /// The click count of the press on the Palette field or the Shelf that opened the open
    /// palette, until the next press while the palette is open.
    palette_opening_press: Option<usize>,
    /// The wait for the hold of `⌘` while `keys_bar` is `Waiting`.
    keys_bar_wait: Option<Task<()>>,
    /// The terminal that this window opened for the install of an Update. A click on the
    /// Update button focuses it while it is open. A terminal with the same rename is not it,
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
    /// Hides the keys bar on the next key.
    _keys_bar_keys: Subscription,
    _settings: Subscription,
    /// Moves the window buttons when a font size command changes the toolbar's height.
    _font_size: Subscription,
    /// Rebuilds `problems` when a read of Claude Code's settings file or a "Turn on" changes
    /// what the box says about the file.
    _claude_notifications: Subscription,
    /// Rebuilds `problems` when a write to the config file fails or a later one succeeds.
    _write_problem: Subscription,
    /// The folder poll and the status poll.
    _polls: Task<()>,
    /// Wakes the polls while the folder poll rests, so that they ask whether it still does.
    poll_wakes: UnboundedSender<()>,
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
/// in `shell_host_connection::spawn`.
struct NewShell<'a> {
    folder: &'a Path,
    shell: Shell,
    /// The terminal's columns and lines of text, which the window draws it with
    /// (`RutaWindow::text_size`).
    size: Size,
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

impl ShellToShow {
    /// `listed`, a shell that the shell host listed, with the program that its start named, or
    /// `None` when it ended since.
    fn attach(listed: ListedShell, saved_folder: &Path, cx: &App) -> Option<ShellToShow> {
        let (pty, events) = shell_host_connection::attach(&listed, saved_folder, cx)?;
        Some(ShellToShow {
            pty,
            events,
            shell: listed.program,
        })
    }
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
                traffic_light_position: Some(look::window_buttons_position(cx)),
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
        let font_size =
            cx.observe_global_in::<settings::FontSizeChange>(window, |_, window, cx| {
                place_window_buttons(window, cx);
            });
        let claude_notifications = cx
            .observe_global::<crate::claude_notifications::ClaudeNotifications>(
                RutaWindow::refresh_problems,
            );
        let write_problem =
            cx.observe_global::<settings::WriteProblem>(RutaWindow::refresh_problems);
        let (poll_wakes, wakes) = unbounded();
        let polls = Self::poll(wakes, window, cx);
        saving::on_close(window, cx);
        let bounds = cx.observe_window_bounds(window, |_, _, cx| crate::windows::save_soon(cx));
        let keys_bar_keys = Self::keys_bar_follows_keys(window, cx);
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.refresh_menu_bar(window, cx);
            // Another app gets the keys and the release of `⌘`, such as the Tab of `⌘Tab`. A
            // `⌘`-click on a window in the background doesn't activate it, so the release of
            // that `⌘` too can go to another app, and the window starts over when it becomes
            // active.
            this.hide_keys_bar(window, cx);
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
            edge_drag: None,
            sidebar: sidebar::WindowSidebar::new(window, cx),
            plain_commands: commands::plain_window_commands(),
            window_title: crate::APP_NAME.into(),
            shown_titles: minimized::ShownTitles::default(),
            keys_bar: crate::keys_bar::KeysBar::default(),
            press_opening_palette: None,
            palette_opening_press: None,
            keys_bar_wait: None,
            focus_handle: cx.focus_handle(),
            _appearance: appearance,
            _bounds: bounds,
            _activation: activation,
            _keys_bar_keys: keys_bar_keys,
            _settings: settings,
            _font_size: font_size,
            _claude_notifications: claude_notifications,
            _write_problem: write_problem,
            _polls: polls,
            poll_wakes,
        }
    }

    /// Takes a round of the status poll once per `STATUS_INTERVAL`, and follows the focused
    /// terminal's folder once per `FOLDER_INTERVAL` between them, until the window has closed.
    /// The two polls share one timer because each wake costs the idle app CPU: a timer of its
    /// own for the status poll cost number 4 of `docs/performance.md` 0.03 % of a core (0.15 %
    /// against 0.12 %). `StatusPoll::wait` decides what each turn waits for. While the folder
    /// poll rests (`StatusPoll::folder_poll_rests`), the timer wakes for the status round only,
    /// unless `wakes` asks first. With 8 idle terminals at a zsh prompt that cut number 4 from
    /// 0.12 % to 0.08 to 0.10 %, and the app's context switches from 48 to 33 a second. While
    /// the status rounds rest too (`StatusPoll::rests`), only `wakes` wakes the polls, which cut
    /// number 4 from 0.07 to 0.22 % to 0.03 to 0.05 %, and the switches from 35 to 70 a second
    /// to 22 to 26. A round never follows the last one sooner than `STATUS_INTERVAL`.
    fn poll(
        mut wakes: UnboundedReceiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            let mut status_due = executor.now() + STATUS_INTERVAL;
            let until_round = |executor: &BackgroundExecutor, due: Instant| {
                due.saturating_duration_since(executor.now())
            };
            // An update fails only once the window has closed.
            while let Ok(wait) = this.update(cx, |this, cx| {
                let focused = this.focused_report(cx);
                let until_round = until_round(&executor, status_due);
                this.status_poll.wait(focused, until_round, FOLDER_INTERVAL)
            }) {
                match wait {
                    Wait::Wake => {
                        if wakes.next().await.is_none() {
                            break;
                        }
                    }
                    Wait::WakeOrTimer(duration) => {
                        futures::future::select(executor.timer(duration), wakes.next()).await;
                    }
                    Wait::Timer(duration) => {
                        executor.timer(duration).await;
                        while wakes.try_recv().is_ok() {}
                    }
                }
                let Ok(round_is_due) = this.update(cx, |this, _| {
                    let until_round = until_round(&executor, status_due);
                    this.status_poll.is_round_due(until_round)
                }) else {
                    break;
                };
                if round_is_due {
                    status_due = executor.now() + STATUS_INTERVAL;
                    if status_poll::take_status_round(&this, cx).await.is_err() {
                        break;
                    }
                } else if this.update(cx, Self::follow_focused_folder).is_err() {
                    break;
                }
            }
        })
    }

    /// Whether the window takes no round of the status poll (`StatusPoll::rests`).
    #[cfg(all(test, unix))]
    pub(crate) fn status_poll_rests(&self) -> bool {
        self.status_poll.rests()
    }

    /// Ends the rest of the status poll, because input went to a terminal's shell or its
    /// output arrived.
    fn end_status_rest(&mut self) {
        let rested = self.status_poll.rests();
        self.status_poll =
            std::mem::take(&mut self.status_poll).after_input_or_output(Instant::now());
        if rested {
            self.wake_polls();
        }
    }

    /// Whether the folder poll rests for the focused terminal (`StatusPoll::folder_poll_rests`).
    fn focused_folder_poll_rests(&self, cx: &App) -> bool {
        self.focused_report(cx)
            .is_some_and(|(id, report)| self.status_poll.folder_poll_rests(id, report))
    }

    /// The focused terminal and its shell's report of OSC 133 marks.
    fn focused_report(&self, cx: &App) -> Option<(TerminalId, CommandReport)> {
        let id = self.arrangement.focused()?;
        Some((id, self.focused_view()?.read(cx).pty().command_report()))
    }

    /// Wakes the polls, so that they ask whether the folder poll still rests and follow the
    /// focused terminal's folder.
    fn wake_polls(&self) {
        // The send fails only once the polls have ended with the window.
        let _ = self.poll_wakes.unbounded_send(());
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
    /// the menu bar, the notifications or what follows a move of the focus.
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
        if effects.focus_moved {
            self.follow_focus(window, cx);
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
    pub(super) fn palette(&self) -> Option<&Entity<PaletteView>> {
        let OpenBox::Palette(subscribed) = self.over_grid.open_box()? else {
            return None;
        };
        Some(&subscribed.view)
    }

    /// The palette's file search, while the palette shows Files.
    #[cfg(all(test, unix))]
    fn file_search<'a>(&'a self, cx: &'a App) -> Option<&'a crate::file_search::FileSearch> {
        let palette = self.palette()?.read(cx).palette();
        (palette.scope() == Scope::Files).then(|| palette.file_search())
    }

    /// The palette's search in files, while the palette shows In files.
    #[cfg(all(test, unix))]
    fn search_in_files<'a>(
        &'a self,
        cx: &'a App,
    ) -> Option<&'a crate::search_in_files::SearchInFiles> {
        let palette = self.palette()?.read(cx).palette();
        (palette.scope() == Scope::InFiles).then(|| palette.search_in_files())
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
        self.split_terminal(self.longer_side(window, cx), folder, None, window, cx)
    }

    /// Whether the focused terminal is big enough for `open_terminal` to split it.
    fn has_room_to_open_terminal(&self, window: &Window, cx: &App) -> bool {
        self.arrangement.split(self.longer_side(window, cx)).is_ok()
    }

    /// The split of "New terminal" and of a terminal that the app opens, such as the terminal
    /// of "Open in editor": along the focused terminal's longer side on screen.
    pub(super) fn longer_side(&self, window: &Window, cx: &App) -> Split {
        Split::LongerSide(self.cell_shape(window, cx))
    }

    /// The shape of a cell of the grid as the window draws it, which decides a terminal's
    /// longer side (`docs/design.md`, Grid and terminals).
    pub(super) fn cell_shape(&self, window: &Window, cx: &App) -> CellShape {
        let grid = self.grid_size_on_screen(window, cx);
        self.arrangement
            .grid()
            .cell_shape(f32::from(grid.width), f32::from(grid.height))
    }

    /// The size of the grid in pixels, as `render` lays it out.
    fn grid_size_on_screen(&self, window: &Window, cx: &App) -> gpui::Size<Pixels> {
        self.grid_frame(self.sidebar_width(window, cx), window, cx)
            .grid_size(window.viewport_size())
    }

    /// The columns and lines of text of terminal `id` in `arrangement`, as the window would
    /// draw it now, or `INITIAL_SIZE` while the grid doesn't show it. A new shell starts at this
    /// size, so its restored text and its first output wrap where the terminal shows them, and
    /// the first paint narrows nothing (`docs/design.md`, Windows and quitting).
    fn text_size(
        &self,
        arrangement: &Arrangement,
        id: TerminalId,
        window: &Window,
        cx: &App,
    ) -> Size {
        let Some((_, rect)) = arrangement.shown().find(|(shown, _)| *shown == id) else {
            return INITIAL_SIZE;
        };
        let grid = self.grid_size_on_screen(window, cx);
        let text = look::terminal_text_insets(cx).text_area(
            rect,
            arrangement.grid(),
            Area {
                width: f32::from(grid.width),
                height: f32::from(grid.height),
            },
        );
        let character_cell = CharacterCellSize {
            width: f32::from(look::character_width(window, cx)),
            height: f32::from(look::character_height(cx)),
        };
        let (columns, lines) = character_cell.terminal_size(text.width, text.height);
        character_cell.pty_size(columns, lines)
    }

    /// Where the grid lies in this window, beside a sidebar of `sidebar_width` while it shows,
    /// over the Shelf while a terminal is minimized, and left of the preview while it shows
    /// beside the grid.
    fn grid_frame(&self, sidebar_width: f32, window: &Window, cx: &App) -> GridFrame {
        let frame = self.frame_without_panel(sidebar_width, cx);
        let room = preview::panel_room(&frame, window, cx);
        let beside = self
            .preview()
            .is_some_and(|view| room.shown(view.read(cx).place()) == Place::Beside);
        GridFrame {
            panel_width: beside.then(|| self.panel_width(room, cx)),
            ..frame
        }
    }

    /// Where the grid would lie in this window without the preview beside it.
    fn frame_without_panel(&self, sidebar_width: f32, cx: &App) -> GridFrame {
        GridFrame {
            sidebar_width: self.sidebar_state(cx).shown.then_some(sidebar_width),
            toolbar_height: look::toolbar_height(cx),
            shelf_height: (!self.arrangement.minimized().is_empty())
                .then(|| look::control_height(cx)),
            panel_width: None,
        }
    }

    /// The room in this window for the preview beside the grid.
    fn panel_room(&self, window: &Window, cx: &App) -> PanelRoom {
        let frame = self.frame_without_panel(self.sidebar_width(window, cx), cx);
        preview::panel_room(&frame, window, cx)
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
            size: self.text_size(&placed, id, window, cx),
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

    /// Starts the shell of `start`, below its restored text, and resumes the Claude Code
    /// session that the restored shell names. When the shell can't start, the problems box
    /// says why, and the window's terminals stay as they were because none of them has
    /// changed yet.
    fn start_shell(&mut self, start: NewShell, cx: &mut Context<Self>) -> Option<ShellToShow> {
        let NewShell {
            folder,
            shell,
            size,
            restored,
        } = start;
        let (pty, events) = match shell_host_connection::spawn(&shell, folder, size, &restored, cx)
        {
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
                    TerminalEvent::Reported => {
                        if this.arrangement.focused() == Some(id) {
                            this.wake_polls();
                        }
                    }
                    TerminalEvent::InputOrOutput => this.end_status_rest(),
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
                // GPUI calls focus listeners inside a draw and drops a notify made there, so
                // the window would draw the new focus only at the next key or output.
                cx.defer_in(window, |_, _, cx| cx.notify());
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

    /// Gives the keyboard to the terminal the arrangement has focused. What else a move of
    /// the focus asks of the window follows the change of the arrangement (`set_arrangement`).
    fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.arrangement.focused().and_then(|id| self.terminal(id));
        match focused {
            Some(view) => view.read(cx).keyboard_handle(cx).focus(window, cx),
            None => self.focus_handle.focus(window, cx),
        }
        cx.notify();
    }

    /// Does what a move of the focus asks of the window besides the keyboard
    /// (`Effects::focus_moved`): the marks of the focused terminal go, the sidebar follows its
    /// folder, and the polls wake, because the folder poll may rest for the terminal that had
    /// the focus and not for this one.
    fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.see_focused(window, cx);
        self.follow_focused_folder(cx);
        self.wake_polls();
    }

    /// Focuses terminal `id` and gives it the keyboard, as a press on its title does.
    fn focus_on(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        if self.change_arrangement(|arrangement| arrangement.focus(id), window, cx) {
            self.focus_terminal(window, cx);
        }
    }

    /// Gives the keyboard to terminal `id`, restored first when it is minimized, as
    /// `Arrangement::show` decides. A box over the window and the preview close, because they
    /// cover the grid and would stay drawn without the keyboard. Every way of restoring comes
    /// here. Does nothing for a terminal that the window doesn't have, or one that doesn't fit
    /// back on the grid.
    fn give_keyboard_to(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.arrangement.show(id, self.cell_shape(window, cx)) else {
            return;
        };
        self.set_arrangement(shown, window, cx);
        self.change_over_grid(Transition::TerminalTakesKeyboard, window, cx);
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
        place_window_buttons(window, cx);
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

    /// Opens the command palette on `scope`. Files and In files search the root of the file
    /// tree, with the git-ignored files only when the tree shows them. The sidebar follows the
    /// focused terminal also while it is hidden, so they work either way.
    pub(super) fn open_palette(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let config = settings::config(cx);
        let terminals = palette::terminals(
            config,
            Platform::current(),
            &self.arrangement.grid_terminals(),
            self.arrangement.focused(),
            &self.arrangement.minimized_terminals(),
        );
        let commands = palette::commands(
            config,
            Platform::current(),
            crate::updates::offer(cx),
            PathInView::of(self.sidebar_state(cx), self.preview().is_some()),
            crate::claude_notifications::is_offered(cx),
        );
        let palette = Palette::new(scope, terminals, commands)
            .with_settings(SettingsScope::new(Platform::current()));
        let sidebar = self.sidebar(cx);
        let location = sidebar.location().cloned();
        let show_ignored = sidebar.show_ignored();
        // The shell and the editor without a key in the config file are the ones a new
        // terminal and "Open in editor" run.
        let defaults = Defaults::new(self.shell.clone(), &default_editor());
        self.palette_opening_press = self.press_opening_palette.take();
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let view = cx
                .new(|cx| PaletteView::new(palette, location, show_ignored, defaults, window, cx));
            OpenBox::Palette(Self::open_subscribed_view(
                view,
                window,
                cx,
                |this, event: &PaletteEvent, window, cx| match event {
                    PaletteEvent::ChooseTheme(appearance) => {
                        this.open_theme_picker_in_place(*appearance, window, cx);
                    }
                    PaletteEvent::Run(target) => {
                        this.write_palettes_field(window, cx);
                        this.close_box(window, cx);
                        this.run(*target, window, cx);
                    }
                    // The preview takes the keyboard in the palette's place, and its Esc gives
                    // it to the terminal (`docs/design.md`, Find a file).
                    PaletteEvent::Open { path, at, opener } => {
                        this.write_palettes_field(window, cx);
                        this.open_preview(
                            crate::sidebar::Target::File(path.clone()),
                            *at,
                            *opener,
                            window,
                            cx,
                        );
                    }
                    PaletteEvent::Dismiss => this.close_box(window, cx),
                },
            ))
        });
    }

    /// Runs an entry of the palette from where the keyboard returned when the palette closed,
    /// so that a command reaches the same handler as its key would there: the terminal's, the
    /// sidebar's, the preview's, the window's or the app's. A click on the Update button runs its
    /// offer here too.
    fn run(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Command(command) => window.dispatch_action(action(command), cx),
            Target::Terminal(id) => self.give_keyboard_to(id, window, cx),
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
        let split = self.longer_side(window, cx);
        self.split_terminal(split, folder, None, window, cx);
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
        let preview = self.preview_place(window, cx);
        match keyboard::focus_towards(keyboard, direction, &self.arrangement, shown, preview) {
            FocusMove::Stay => {}
            FocusMove::FocusedTerminal => self.focus_terminal(window, cx),
            FocusMove::Terminal(arrangement) => {
                self.set_arrangement(arrangement, window, cx);
                self.focus_terminal(window, cx);
            }
            FocusMove::Sidebar => self.focus_sidebar(window, cx),
            FocusMove::Preview => {
                if let Some(view) = self.preview() {
                    view.read(cx).keyboard_handle(cx).focus(window, cx);
                }
            }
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
        // A frame reuses the last paint of each terminal whose view didn't notify and whose
        // bounds stayed, so a phase of the cursor's blink paints one terminal of eight. With
        // 8 terminals, number 4 with `cursor.blink = true` went from 0.72 to 0.63 % and number
        // 6 from 0.52 to 0.33 ms (`docs/performance.md`, Speed).
        let view = self.terminals.get(&id).map(|terminal| {
            terminal
                .view
                .clone()
                .cached(StyleRefinement::default().size_full())
        });
        let columns = f32::from(self.arrangement.grid().columns());
        let rows = f32::from(self.arrangement.grid().rows());
        let insets = look::terminal_text_insets(cx);
        div()
            .absolute()
            .left(relative(f32::from(rect.x) / columns))
            .top(relative(f32::from(rect.y) / rows))
            .w(relative(f32::from(rect.width) / columns))
            .h(relative(f32::from(rect.height) / rows))
            .p(px(insets.gap))
            .child(
                div()
                    .debug_selector(move || format!("terminal-{}: {}", id.0, focus_word(focused)))
                    .relative()
                    .size_full()
                    .bg(look::hsla(theme.terminal(focused)))
                    .rounded(px(TERMINAL_CORNER))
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
                            .px(px(insets.padding))
                            .children(view),
                    )
                    .map(|terminal| self.mark_drop_target(id, terminal, cx))
                    .map(|terminal| Self::take_drops(id, terminal, cx)),
            )
            .into_any_element()
    }

    /// The command palette or "Choose theme" at the palette's place, or the welcome at the
    /// place of a list, `at_list_place`, each on the window's middle. A click beside it closes
    /// it, also a click on the sidebar.
    fn render_box_over_window(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let layer = match self.drawn_box(cx)? {
            Drawn::Palette(view) => {
                let content = div()
                    .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, _, _| {
                        this.palette_opening_press = None;
                    }))
                    .child(view);
                let content = at_palette_place(content, window, cx);
                Self::backdrop(content, Self::click_beside_palette, cx)
            }
            Drawn::List(view) => at_list_place(
                Self::backdrop(
                    div().max_w_full().child(view),
                    |this, _, window, cx| this.click_outside_box(window, cx),
                    cx,
                ),
                cx,
            ),
            Drawn::ByItsKind => return None,
        };
        Some(deferred(layer))
    }

    /// Closes the palette for a click beside it, after its open field writes, as the
    /// keyboard leaving the field writes it. The press that follows the one that opened the
    /// palette from the Palette field or the Shelf, in the same double click, leaves it open:
    /// the box leaves those uncovered, so that press lands beside the box.
    fn click_beside_palette(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let follows_opening_press = self
            .palette_opening_press
            .take()
            .is_some_and(|opening| event.click_count == opening + 1);
        if follows_opening_press {
            return;
        }
        self.write_palettes_field(window, cx);
        self.click_outside_box(window, cx);
    }

    /// Writes the open field of a row of the settings in the open palette, before the palette
    /// closes and drops it.
    fn write_palettes_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(OpenBox::Palette(subscribed)) = self.over_grid.open_box() {
            let view = subscribed.view.clone();
            view.update(cx, |view, cx| view.write_open_field(window, cx));
        }
    }

    /// A layer over the whole window with a box over the window on it. A press of any mouse
    /// button beside the box runs `close`, and a press on the box stays there
    /// (`docs/design.md`, Mouse).
    fn backdrop(
        content: Div,
        close: fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        occluding_layer()
            .on_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    close(this, event, window, cx);
                }),
            )
            .child(content.on_any_mouse_down(|_, _, cx| cx.stop_propagation()))
    }

    /// A layer that keeps the mouse from what lies under it, where a press of one of `buttons`
    /// runs `close`.
    fn closing_layer(
        buttons: &[MouseButton],
        close: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        buttons.iter().fold(occluding_layer(), |layer, &button| {
            layer.on_mouse_down(
                button,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    close(this, window, cx);
                }),
            )
        })
    }

    /// The problems box as wide as the terminals of `frame` and with its bottom where theirs
    /// is, on the window's middle, or on the terminals' middle while the preview shows beside
    /// the grid. The preview's veil and sheet cover the window under the
    /// toolbar, so the box comes after them to draw over them and take its clicks.
    fn render_problems_over_window(
        &self,
        frame: &GridFrame,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let problems = self.render_problems(cx)?;
        let terminals = f32::from(frame.grid_size(window.viewport_size()).width) - 2. * GAP;
        let across = match frame.panel_width {
            Some(_) => frame.insets(),
            None => Edges::default(),
        };
        Some(
            div()
                .absolute()
                .left(px(across.left))
                .right(px(across.right))
                .bottom(px(frame.padding().bottom + GAP))
                .flex()
                .justify_center()
                .child(problems.w(px(terminals))),
        )
    }

    /// The problems with the config file and the shell, over the bottom of the grid until
    /// they are fixed.
    fn render_problems(&self, cx: &App) -> Option<Div> {
        if self.problems.is_empty() {
            return None;
        }
        let red = look::theme(cx).red();
        Some(
            look::problems_box(cx)
                .p(px(PADDING))
                .debug_selector(|| "problems".into())
                .children(
                    self.problems
                        .iter()
                        .flat_map(|problems| {
                            let heading = div()
                                .text_color(look::hsla(red))
                                .child(problems.heading.clone());
                            std::iter::once(heading)
                                .chain(problems.lines.iter().map(|line| div().child(line.clone())))
                        })
                        .enumerate()
                        .map(|(index, line)| {
                            line.debug_selector(move || format!("problems-line-{index}"))
                        }),
                ),
        )
    }
}

/// Whether an open field of `window` has the keyboard: the rename field, which a click
/// elsewhere ends. A press on a part that takes no keyboard, such as the Sidebar's switch, lets
/// the window take the keyboard from such a field, so the field writes or cancels, and
/// otherwise leaves the keyboard where it is.
pub(crate) fn field_has_keyboard(window: &Window, cx: &App) -> bool {
    window.root::<RutaWindow>().flatten().is_some_and(|root| {
        root.read(cx)
            .over_grid
            .open_box()
            .is_some_and(|open| open.field_has_keyboard(window, cx))
    })
}

/// The width the sidebar of `window` shows, or `None` for a window that isn't a Ruta window.
pub(crate) fn shown_sidebar_width(window: &Window, cx: &App) -> Option<f32> {
    window
        .root::<RutaWindow>()
        .flatten()
        .map(|root| root.read(cx).sidebar_width(window, cx))
}

/// `layer` over the whole window with its child on the window's middle, the sheet's margin under
/// the toolbar and at least the sheet's margin from the terminals' outer sides. The welcome and the
/// boxes drawn like it lie here (`docs/design.md`, Look).
pub(crate) fn at_list_place(layer: Div, cx: &App) -> Div {
    layer
        .flex()
        .justify_center()
        .pt(px(look::toolbar_height(cx) + SHEET_MARGIN))
        .px(px(TERMINALS_INSET + SHEET_MARGIN))
}

/// How far the terminals' outer sides lie inside the window's left and right edges: the gap at
/// the window's edge and the gap around a terminal. The boxes over the window and the preview's
/// sheet keep their margin from there, also over the sidebar.
const TERMINALS_INSET: f32 = 2. * GAP;

/// `content` where the command palette's box lies: the sheet's margin under the toolbar, as the
/// welcome and the preview's sheet, with its middle on the window's middle (`docs/design.md`,
/// Command palette). The box sets its own most height in `palette_frame`.
fn at_palette_place(content: Div, window: &Window, cx: &App) -> Div {
    let across = palette_across(window, cx);
    content
        .absolute()
        .left(px(across.left))
        .top(px(palette_top(cx)))
        .w(px(across.width))
        .flex()
        .flex_col()
}

/// Where the command palette's box lies across `window`.
fn palette_across(window: &Window, cx: &App) -> Across {
    PaletteRoom {
        window: f32::from(window.viewport_size().width),
        spacing: BOX_SPACING,
    }
    .palette_box(look::scaled(PALETTE_WIDTH, cx))
}

/// The width of the command palette's box in `window`, also before the box is laid out.
pub(crate) fn palette_box_width(window: &Window, cx: &App) -> f32 {
    palette_across(window, cx).width
}

/// Where the command palette's box starts: the sheet's margin under the toolbar, so the
/// Palette field shows above it.
fn palette_top(cx: &App) -> f32 {
    look::toolbar_height(cx) + SHEET_MARGIN
}

/// The most height the command palette's box of `window` takes while its rows fit: down to
/// the sheet's margin above the window's bottom edge (`docs/design.md`, Command palette).
pub(crate) fn palette_box_height(window: &Window, cx: &App) -> f32 {
    f32::from(window.viewport_size().height) - palette_top(cx) - SHEET_MARGIN
}

/// Puts the middle of the macOS window buttons on the toolbar's middle, which moves with the
/// font size (`docs/design.md`, Look). The other platforms have no system buttons over the
/// toolbar.
fn place_window_buttons(window: &Window, cx: &App) {
    #[cfg(target_os = "macos")]
    window.set_traffic_light_position(look::window_buttons_position(cx));
    #[cfg(not(target_os = "macos"))]
    let _ = (window, cx);
}

/// What a window with `arrangement` shows as wrong. The config file's problems, why the grid
/// kept its size, why a write to the file failed and why its watch doesn't see changes come
/// under a heading that names the file, why a shell couldn't start under its own, and why
/// Claude Code's notifications didn't turn on under a heading that names Claude Code's
/// settings file. No parts means nothing is wrong.
fn problems(arrangement: &Arrangement, shell_problem: Option<&str>, cx: &App) -> Vec<Problems> {
    let config_lines: Vec<SharedString> = settings::problems(cx)
        .iter()
        .map(|problem| problem.text.clone())
        .chain(arrangement.grid_problem(settings::config(cx).grid))
        .chain(settings::write_problem(cx).map(str::to_string))
        .chain(settings::watch_problems(cx).iter().cloned())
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
        crate::bench::frame_started(cx);
        self.follow_window_title(window);
        let minimized = self.arrangement.minimized_terminals();
        self.shown_titles.follow(&minimized, window, cx);
        let sidebar_shown = self.sidebar_state(cx).shown;
        let terminals: Vec<AnyElement> = self
            .arrangement
            .shown()
            .map(|(id, rect)| self.render_terminal(id, rect, cx))
            .collect();
        let can_drag = self.arrangement.can_drag();
        let sidebar_width = self.sidebar_width(window, cx);
        let grid_frame = self.grid_frame(sidebar_width, window, cx);
        if let Some(view) = self.preview().cloned() {
            // The preview draws after the window in this frame, so its header's move button
            // offers the place it doesn't show in now.
            let shown = grid_frame.preview_place();
            let was = view.update(cx, |view, _| view.set_shown_place(shown));
            if was.goes_over(shown) {
                // The keyboard moves after the frame, because focus doesn't change while the
                // window draws.
                cx.defer_in(window, |this, window, cx| {
                    this.change_over_grid(Transition::PreviewGoesOverGrid, window, cx);
                });
            }
        }
        let grid_padding = grid_frame.padding();
        let shelf_width = f32::from(grid_frame.grid_size(window.viewport_size()).width) - 2. * GAP;
        let veil = self.render_veil(&grid_frame, cx);
        let veiled = veil.is_some();
        let sidebar_veil = self.render_sidebar_veil(&grid_frame, cx);
        let shelf_view = self.render_shelf(minimized, shelf_width, veil.is_some(), window, cx);
        let theme = look::theme(cx);
        div()
            .size_full()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_modifiers_changed(cx.listener(Self::keys_bar_modifiers_changed))
            .map(|root| self.on_commands(root, cx))
            // The menu bar's own items, which no key runs.
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &ZoomWindow, window, _| window.zoom_window()))
            .bg(look::hsla(theme.window_background))
            .map(|root| look::root_text(root, cx))
            .flex()
            .flex_col()
            .child(self.render_toolbar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mt(px(grid_padding.top))
                    .relative()
                    .flex()
                    .children(self.render_sidebar(sidebar_width, sidebar_veil, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .relative()
                            .pr(px(grid_padding.right))
                            .pb(px(grid_padding.bottom))
                            .pl(px(grid_padding.left))
                            .child(
                                div()
                                    .debug_selector(|| "grid".into())
                                    .relative()
                                    .size_full()
                                    .when(can_drag, |grid| grid.child(self.render_drag_layer(cx)))
                                    .children(terminals),
                            )
                            .children(veil)
                            .children(shelf_view.map(|shelf| {
                                shelf
                                    .absolute()
                                    .bottom(px(BOX_SPACING))
                                    .left(px(grid_padding.left + GAP))
                                    .right(px(grid_padding.right + GAP))
                            }))
                            .children(self.render_panel(&grid_frame, cx)),
                    )
                    // A key may hide the sidebar or close the preview during a drag of its edge,
                    // and the edge's release still ends the drag. The veil takes a new press.
                    .when(
                        (sidebar_shown && !veiled) || self.is_dragging_edge(Edge::Sidebar),
                        |row| row.child(self.render_edge(Edge::Sidebar, sidebar_width, cx)),
                    )
                    .children(
                        grid_frame
                            .panel_width
                            .or_else(|| self.is_dragging_edge(Edge::Panel).then_some(0.))
                            .map(|width| {
                                let x = Self::panel_edge_x(width, window);
                                self.render_edge(Edge::Panel, x, cx)
                            }),
                    )
                    .children(self.render_sheet(&grid_frame, window))
                    .children(self.render_problems_over_window(&grid_frame, window, cx))
                    .child(self.render_keys_bar(grid_padding.bottom, cx)),
            )
            .children(self.render_box_over_window(window, cx))
            .children(self.render_menu(window, cx))
    }
}

/// Where the grid lies in a window: under the toolbar, right of the sidebar while it shows,
/// over the Shelf while it shows, and inside the gaps at the window's other edges. `render`
/// lays the window out by it, and the window measures the grid's cells by it.
struct GridFrame {
    /// The sidebar's width, or `None` while it is hidden.
    sidebar_width: Option<f32>,
    toolbar_height: f32,
    /// The Shelf's height, or `None` while it is hidden.
    shelf_height: Option<f32>,
    /// The width of the preview beside the grid, or `None` while it doesn't show there.
    panel_width: Option<f32>,
}

impl GridFrame {
    /// Where an open preview shows: beside the grid while the frame has room for its panel,
    /// and over the window otherwise.
    fn preview_place(&self) -> Place {
        match self.panel_width {
            Some(_) => Place::Beside,
            None => Place::Over,
        }
    }

    /// The padding around the grid in its column under the toolbar and right of the sidebar:
    /// the gaps at the window's right and bottom edges, and at its left edge while the sidebar
    /// is hidden. The sidebar's own padding separates it from the grid. The top is a gap less,
    /// because the toolbar's space under its controls is the space above the first terminal,
    /// so the grid's top edge lies a gap above the toolbar's bottom (`docs/design.md`, Look).
    /// The row of the sidebar and the grid moves up by it, so the sidebar's first row stays
    /// level with the first terminal. The Shelf lies in the bottom padding, a box's space from
    /// the window's bottom edge and from the terminals. The preview beside the grid lies in the
    /// right padding, a box's space from the window's right edge and from the terminals.
    fn padding(&self) -> Edges<f32> {
        Edges {
            top: -GAP,
            right: GAP + self.panel_width.map_or(0., |width| width + BOX_SPACING),
            bottom: GAP + self.shelf_height.map_or(0., |height| height + BOX_SPACING),
            left: if self.sidebar_width.is_some() {
                0.
            } else {
                GAP
            },
        }
    }

    /// How far the grid's edges lie from the window's.
    fn insets(&self) -> Edges<f32> {
        let padding = self.padding();
        Edges {
            top: self.toolbar_height + padding.top,
            right: padding.right,
            bottom: padding.bottom,
            left: self.sidebar_width.unwrap_or(0.) + padding.left,
        }
    }

    /// The size of the grid in a window whose viewport is `viewport`.
    fn grid_size(&self, viewport: gpui::Size<Pixels>) -> gpui::Size<Pixels> {
        let insets = self.insets();
        size(
            viewport.width - px(insets.left + insets.right),
            viewport.height - px(insets.top + insets.bottom),
        )
    }
}

/// How a debug selector names the look of a terminal with the focus or without it, so a window
/// test can read which look the last frame drew.
fn focus_word(focused: bool) -> &'static str {
    if focused { "focused" } else { "unfocused" }
}

/// A layer over the whole window that keeps the mouse from what lies under it, as the backdrop
/// of a box over the window and the layer behind a sheet are.
fn occluding_layer() -> Div {
    div().absolute().inset_0().occlude()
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
mod edges;
mod keys_bar;
mod menu;
mod minimized;
mod mouse;
mod notifications;
mod over_grid;
mod preview;
mod sidebar;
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
#[cfg(test)]
pub(crate) use edges::tests::drag_sidebar_edge;
pub(crate) use notifications::start_notifications;
pub(crate) use titles::render_mark;

mod saving;

// The window tests type POSIX commands into `/bin/sh`, and the screenshot tests need a text
// system that GPUI makes public on macOS and Linux only.
#[cfg(all(test, unix))]
mod tests;
