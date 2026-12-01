//! One Ruta window: its arrangement of terminals on the grid, and the commands on it. This
//! module is in the shell. All state of a window lives in `RutaWindow`, so a second window is a
//! second `RutaWindow`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Render, SharedString, Subscription, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, deferred, div, point, prelude::*, px,
    relative, size,
};

use crate::actions::{
    About, CloseTerminal, CommandPalette, DecreaseFontSize, DistributeEvenly, Focus,
    IncreaseFontSize, MinimizeWindow, NewTerminal, OpenConfig, ResetFontSize, Resize,
    SplitOneAboveTheOther, SplitSideBySide, Swap, ToggleFullScreen, WINDOW_CONTEXT, ZoomTerminal,
    ZoomWindow, action, shown_key,
};
use crate::arrangement::Arrangement;
use crate::command::Platform;
use crate::file_search_view::FileSearchView;
use crate::grid::{Rect, Split, TerminalId};
use crate::keyboard::{self, FocusMove, Keyboard};
use crate::look::{
    self, BAR_ITEM_GAP, CORNER_RADIUS, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, GAP,
    LIST_OVER_GRID_TOP, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, PADDING, PADDING_BOTTOM,
    WINDOW_BUTTONS_WIDTH, WINDOW_BUTTONS_X, WINDOW_BUTTONS_Y,
};
use crate::palette::{self, Target};
use crate::palette_view::{PaletteEvent, PaletteView};
use crate::pty::{Pty, Shell};
use crate::settings;
use crate::terminal_view::{INITIAL_SIZE, TerminalEvent, TerminalView};

/// One window: its terminals, the sidebar and the lists and menus over the grid.
pub(crate) struct RutaWindow {
    arrangement: Arrangement,
    terminals: HashMap<TerminalId, Terminal>,
    shell: Shell,
    /// Present while a box over the grid has the keyboard.
    over_grid: Option<BoxOverGrid>,
    /// Present while the preview is open.
    preview: Option<sidebar::OpenPreview>,
    drag: Option<crate::pointer::Drag>,
    sidebar: sidebar::WindowSidebar,
    /// The title the window last gave the system, so that a render asks the system again only
    /// when the focused terminal's title changed.
    window_title: String,
    focus_handle: FocusHandle,
    _appearance: Subscription,
    _activation: Subscription,
    _settings: Subscription,
    _status_timer: Task<()>,
}

struct Terminal {
    view: Entity<TerminalView>,
    _subscriptions: [Subscription; 2],
}

/// A box over the grid while it is open. It has the keyboard until it closes, and one box
/// opening closes the other.
struct BoxOverGrid {
    open: OpenBox,
    /// Where the keyboard was when the first of a run of boxes opened. It goes back there
    /// when the box closes, as `keyboard::back_to` says.
    returns_to: Keyboard,
}

enum OpenBox {
    Palette(Overlay<PaletteView>),
    FileSearch(Overlay<FileSearchView>),
    Menu(menu::OpenMenu),
    Rename(minimized::Renaming),
}

/// A view over the grid while it is open: the palette, the file search, the preview or the
/// context menu. Dropping it ends the window's subscription to the view's events.
struct Overlay<V> {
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

    /// A window whose first terminal runs `shell` in `folder`. Later terminals run the same
    /// shell.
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
        let status_timer = Self::every(STATUS_INTERVAL, RutaWindow::update_statuses, window, cx);
        saving::ask_before_closing(window, cx);
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.refresh_menu_bar(window, cx);
            this.see_focused(window, cx);
        });
        // A window that closes closes its terminals, and their notifications go with them.
        let window_id = window.window_handle().window_id();
        cx.on_release(move |this: &mut Self, cx| this.dismiss_all(window_id, cx))
            .detach();
        RutaWindow {
            arrangement,
            terminals: HashMap::new(),
            shell,
            over_grid: None,
            preview: None,
            drag: None,
            sidebar: sidebar::WindowSidebar::new(window, cx),
            window_title: crate::APP_NAME.into(),
            focus_handle: cx.focus_handle(),
            _appearance: appearance,
            _activation: activation,
            _settings: settings,
            _status_timer: status_timer,
        }
    }

    /// Runs `poll` on the window once per `interval` until the window closes.
    fn every(
        interval: Duration,
        poll: fn(&mut Self, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if this.update_in(cx, poll).is_err() {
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
            attention::dismiss(window_id, id, cx);
        }
        cx.notify();
    }

    /// The view of terminal `id`, on the grid or minimized.
    pub(crate) fn terminal(&self, id: TerminalId) -> Option<&Entity<TerminalView>> {
        self.terminals.get(&id).map(|terminal| &terminal.view)
    }

    /// The command palette, while it is open.
    #[cfg(test)]
    pub(crate) fn palette(&self) -> Option<&Entity<PaletteView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::Palette(overlay) => Some(&overlay.view),
            OpenBox::FileSearch(_) | OpenBox::Menu(_) | OpenBox::Rename(_) => None,
        }
    }

    /// What this window shows as wrong: the config file's problems, and why the grid kept
    /// its size.
    pub(crate) fn problems(&self, cx: &App) -> Vec<String> {
        settings::problems(cx)
            .iter()
            .cloned()
            .chain(self.arrangement.grid_problem(settings::config(cx).grid))
            .collect()
    }

    /// Whether any terminal of this window has a command in the foreground.
    pub(crate) fn has_running_command(&self, cx: &App) -> bool {
        self.terminals
            .values()
            .any(|terminal| terminal.view.read(cx).pty().has_running_command())
    }

    fn open_terminal(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TerminalId> {
        self.split_terminal(Split::LongerSide, folder, window, cx)
    }

    fn split_terminal(
        &mut self,
        split: Split,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TerminalId> {
        let (arrangement, id) = self.arrangement.split(split).ok()?;
        self.set_arrangement(arrangement, window, cx);
        let started = self.start_shell(id, folder, None, window, cx);
        self.focus_terminal(window, cx);
        started.then_some(id)
    }

    /// Starts the shell of a terminal that the arrangement already has, with `name` as its
    /// rename. When the shell can't start, the terminal leaves the arrangement. Says whether
    /// the shell started.
    fn start_shell(
        &mut self,
        id: TerminalId,
        folder: &Path,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (pty, events) = match Pty::spawn(&self.shell, folder, INITIAL_SIZE) {
            Ok(spawned) => spawned,
            Err(error) => {
                eprintln!("ruta: could not start {}: {error:#}", self.shell.program);
                self.change_arrangement(|arrangement| Some(arrangement.close(id)?.0), window, cx);
                return false;
            }
        };
        let view = cx.new(|cx| TerminalView::new(pty, events, window, cx));
        let focus_handle = view.read(cx).focus_handle(cx);
        let subscriptions = [
            cx.subscribe_in(
                &view,
                window,
                move |this, _, event, window, cx| match event {
                    TerminalEvent::Exited => {
                        this.remove_terminal(id, Arrangement::exit, window, cx);
                    }
                    TerminalEvent::Bell => this.ring(id, window, cx),
                    TerminalEvent::Title(title) => {
                        this.change_arrangement(
                            |arrangement| arrangement.set_program_title(id, title.as_deref()),
                            window,
                            cx,
                        );
                    }
                },
            ),
            // A click moves the keyboard to a terminal, and the arrangement follows it.
            cx.on_focus(&focus_handle, window, move |this, window, cx| {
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
        let shell = self.shell.name().to_string();
        self.change_arrangement(
            |arrangement| arrangement.started(id, &shell, name),
            window,
            cx,
        );
        true
    }

    /// Takes terminal `id` out of the window. `take_out` is `Arrangement::close` for a close
    /// the user asked for, or `Arrangement::exit` for a shell that exited, which differ in
    /// whether a zoom stays.
    fn remove_terminal(
        &mut self,
        id: TerminalId,
        take_out: fn(&Arrangement, TerminalId) -> Option<(Arrangement, Rect)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_arrangement(|arrangement| Some(take_out(arrangement, id)?.0), window, cx);
        if let Some(terminal) = self.terminals.remove(&id) {
            // The last painted frame keeps the view alive until the next frame, so the PTY
            // would only drop then.
            terminal.view.read(cx).pty().hang_up();
        }
        if self.arrangement.is_empty() {
            window.remove_window();
            return;
        }
        self.focus_terminal(window, cx);
    }

    /// Gives the keyboard to the terminal the arrangement has focused.
    fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.arrangement.focused().and_then(|id| self.terminal(id));
        match focused {
            Some(view) => view.read(cx).focus_handle(cx).focus(window, cx),
            None => self.focus_handle.focus(window, cx),
        }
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
        cx.notify();
    }

    /// The macOS app menu's "About Ruta".
    fn about(_: &About, window: &mut Window, cx: &mut App) {
        let answer = window.prompt(
            gpui::PromptLevel::Info,
            crate::APP_NAME,
            Some(concat!("Version ", env!("CARGO_PKG_VERSION"))),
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
    /// makes the folder so that the editor can save the file, and never writes the file
    /// (`docs/design.md`, Config).
    fn open_config(_: &mut Self, _: &OpenConfig, window: &mut Window, cx: &mut Context<Self>) {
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
                this.open_in_editor_from(start.as_deref(), &path, window, cx);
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

    fn open_palette(&mut self, _: &CommandPalette, window: &mut Window, cx: &mut Context<Self>) {
        let minimized = self.arrangement.minimized_terminals();
        let entries = palette::entries(settings::config(cx), Platform::current(), &minimized);
        let returns_to = self.keyboard_before_box(window, cx);
        let view = cx.new(|cx| PaletteView::new(entries, window, cx));
        let palette = Self::open_overlay(
            view,
            window,
            cx,
            |this, event: &PaletteEvent, window, cx| {
                this.close_box(window, cx);
                if let PaletteEvent::Run(target) = event {
                    this.run(*target, window, cx);
                }
            },
        );
        self.open_box(OpenBox::Palette(palette), returns_to, cx);
    }

    /// Opens `view` over the window. It takes the keyboard, and `on_event` gets its events.
    fn open_overlay<V, E>(
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_event: impl Fn(&mut Self, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> Overlay<V>
    where
        V: Focusable + EventEmitter<E>,
        E: 'static,
    {
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            on_event(this, event, window, cx);
        });
        view.read(cx).focus_handle(cx).focus(window, cx);
        Overlay {
            view,
            _events: events,
        }
    }

    /// Where the keyboard goes back to when a box that opens now closes. A box that replaces an
    /// open one sends it where the open one would have. Call this before the new box takes the
    /// keyboard.
    fn keyboard_before_box(&self, window: &Window, cx: &Context<Self>) -> Keyboard {
        match &self.over_grid {
            Some(open) => open.returns_to,
            None => self.keyboard(window, cx),
        }
    }

    /// Shows `open` over the grid in place of the box that was open.
    fn open_box(&mut self, open: OpenBox, returns_to: Keyboard, cx: &mut Context<Self>) {
        self.over_grid = Some(BoxOverGrid { open, returns_to });
        cx.notify();
    }

    /// Closes the box over the grid and gives the keyboard back to where it was when the box
    /// opened.
    fn close_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(closed) = self.over_grid.take() else {
            return;
        };
        let shown = self.sidebar_state(cx).shown;
        match keyboard::back_to(closed.returns_to, shown, self.preview.is_some()) {
            Keyboard::Grid => self.focus_terminal(window, cx),
            Keyboard::Sidebar => self.focus_sidebar(window, cx),
            Keyboard::Preview => {
                if let Some(open) = &self.preview {
                    open.overlay
                        .view
                        .read(cx)
                        .keyboard_handle(cx)
                        .focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Runs an entry of the palette from the focused terminal, so that a command reaches the
    /// same handler as its key: the terminal's, the window's or the app's.
    fn run(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Command(command) => window.dispatch_action(action(command), cx),
            Target::Minimized(id) => self.restore(id, window, cx),
        }
    }

    fn focused_view(&self) -> Option<&Entity<TerminalView>> {
        self.terminal(self.arrangement.focused()?)
    }

    /// The folder of the focused terminal's foreground process, where a new terminal or a new
    /// window starts.
    pub(crate) fn focused_folder(&self, cx: &App) -> Option<PathBuf> {
        self.focused_view()?.read(cx).pty().folder()
    }

    fn new_terminal(&mut self, _: &NewTerminal, window: &mut Window, cx: &mut Context<Self>) {
        self.split_focused(Split::LongerSide, window, cx);
    }

    fn split_side_by_side(
        &mut self,
        _: &SplitSideBySide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.split_focused(Split::SideBySide, window, cx);
    }

    fn split_one_above_the_other(
        &mut self,
        _: &SplitOneAboveTheOther,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.split_focused(Split::OneAboveTheOther, window, cx);
    }

    /// Adds a terminal that splits the focused one and runs the shell in its folder.
    fn split_focused(&mut self, split: Split, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.focused_folder(cx).unwrap_or_else(home_folder);
        self.split_terminal(split, &folder, window, cx);
    }

    fn close_terminal(&mut self, _: &CloseTerminal, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.arrangement.focused() {
            self.close_with_confirmation(id, window, cx);
        }
    }

    fn focus_towards(
        &mut self,
        &Focus(direction): &Focus,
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

    fn swap_towards(
        &mut self,
        &Swap(direction): &Swap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_arrangement(
            |arrangement| arrangement.swap_towards(direction).ok(),
            window,
            cx,
        );
    }

    fn resize(&mut self, &Resize(direction): &Resize, window: &mut Window, cx: &mut Context<Self>) {
        self.change_arrangement(|arrangement| arrangement.resize(direction).ok(), window, cx);
    }

    fn distribute_evenly(
        &mut self,
        _: &DistributeEvenly,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_arrangement(
            |arrangement| Some(arrangement.distribute_evenly()),
            window,
            cx,
        );
    }

    /// Draws the focused terminal over the whole grid, or ends that, and gives it the keyboard.
    fn zoom_terminal(&mut self, _: &ZoomTerminal, window: &mut Window, cx: &mut Context<Self>) {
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
                        self.render_header(id, focused, cx),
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

    /// The toolbar at the top of the window: the sidebar's two labels above the sidebar, the
    /// focused terminal's folder in the middle, and the minimized bar at the right end. A drag
    /// on it moves the window, and a double click does what the system does for a title bar.
    fn render_toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dim = look::hsla(look::theme(cx).dim);
        // The folder and the branch look alike (`docs/design.md`, Toolbar), and each truncates
        // when the toolbar is narrow.
        let dim_label = || div().min_w_0().truncate().text_color(dim);
        let sidebar_shown = self.sidebar_state(cx).shown;
        // In full screen macOS hides its three buttons.
        let inset = if cfg!(target_os = "macos") && !window.is_fullscreen() {
            WINDOW_BUTTONS_WIDTH
        } else {
            PADDING + GAP
        };
        div()
            .flex_none()
            .h(px(look::toolbar_height(cx)))
            .flex()
            .items_center()
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(BAR_ITEM_GAP))
                    .pl(px(inset))
                    .when(sidebar_shown, |left| {
                        left.w(px(look::scaled(look::SIDEBAR_WIDTH, cx)))
                            .children(self.render_sidebar_labels(cx))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(BAR_ITEM_GAP))
                    .px(px(PADDING))
                    .child(dim_label().children(self.focused_folder_label(cx)))
                    .children(
                        self.branch_label(cx).map(|branch| {
                            dim_label().child(SharedString::from(Arc::clone(branch)))
                        }),
                    )
                    .child(Self::render_commands_label(window, cx)),
            )
            .child(self.render_minimized_bar(window, cx))
    }

    /// The "Commands" label of the toolbar, with the palette's key. A click on it opens the
    /// command palette.
    fn render_commands_label(window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = shown_key(&CommandPalette, None, window);
        look::action_label("Commands", key.as_ref(), look::theme(cx), cx)
            .debug_selector(|| "commands-label".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, window, cx| {
                    // The toolbar under the label would start to move the window.
                    cx.stop_propagation();
                    window.dispatch_action(Box::new(CommandPalette), cx);
                }),
            )
    }

    /// The palette or the file search near the top of the window, over the grid. A click
    /// beside it closes it.
    fn render_list_over_grid(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let view: AnyView = match &self.over_grid.as_ref()?.open {
            OpenBox::Palette(overlay) => overlay.view.clone().into(),
            OpenBox::FileSearch(overlay) => overlay.view.clone().into(),
            OpenBox::Menu(_) | OpenBox::Rename(_) => return None,
        };
        Some(deferred(
            Self::backdrop(div().child(view), &[MouseButton::Left], Self::close_box, cx)
                .flex()
                .justify_center()
                .pt(px(look::toolbar_height(cx) + LIST_OVER_GRID_TOP)),
        ))
    }

    /// A layer over the whole window with `content` on it. A press of one of `buttons` beside
    /// the content runs `close`, and a press on the content stays there.
    fn backdrop(
        content: Div,
        buttons: &[MouseButton],
        close: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> Div {
        let content = buttons.iter().fold(content, |content, &button| {
            content.on_mouse_down(button, |_, _, cx| cx.stop_propagation())
        });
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
            .child(content)
    }

    /// The problems with the config file, over the bottom of the grid until they are fixed.
    fn render_problems(&self, cx: &App) -> Option<impl IntoElement> {
        let problems = self.problems(cx);
        if problems.is_empty() {
            return None;
        }
        let theme = look::theme(cx);
        let red = theme.red();
        let heading = format!(
            "{} has a problem, so the last good settings stay:",
            crate::config::path().display()
        );
        Some(
            look::problems_box(cx)
                .absolute()
                .left(px(GAP))
                .right(px(GAP))
                .bottom(px(GAP))
                .px(px(PADDING))
                .py(px(PADDING_BOTTOM))
                .child(div().text_color(look::hsla(red)).child(heading))
                .children(problems.into_iter().map(|problem| div().child(problem))),
        )
    }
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
        div()
            .size_full()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::new_terminal))
            .on_action(cx.listener(Self::split_side_by_side))
            .on_action(cx.listener(Self::split_one_above_the_other))
            .on_action(cx.listener(Self::close_terminal))
            .on_action(cx.listener(Self::focus_towards))
            .on_action(cx.listener(Self::swap_towards))
            .on_action(cx.listener(Self::resize))
            .on_action(cx.listener(Self::distribute_evenly))
            .on_action(cx.listener(Self::zoom_terminal))
            // The font size commands change every window, so they don't touch this one.
            .on_action(|_: &IncreaseFontSize, _, cx| settings::increase_font_size(cx))
            .on_action(|_: &DecreaseFontSize, _, cx| settings::decrease_font_size(cx))
            .on_action(|_: &ResetFontSize, _, cx| settings::reset_font_size(cx))
            .on_action(cx.listener(Self::open_palette))
            .on_action(cx.listener(Self::open_config))
            .on_action(Self::about)
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &ZoomWindow, window, _| window.zoom_window()))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| {
                window.toggle_fullscreen();
            }))
            .map(|root| Self::on_minimized_actions(root, cx))
            .map(|root| Self::on_sidebar_actions(root, cx))
            .on_action(cx.listener(Self::find_file))
            .bg(look::hsla(theme.window_background))
            .map(|root| look::root_text(root, cx))
            .flex()
            .flex_col()
            .child(self.render_toolbar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children(self.render_sidebar(cx))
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
                                    .relative()
                                    .size_full()
                                    .when(can_drag, |grid| grid.child(self.render_drag_layer(cx)))
                                    .children(terminals)
                                    .children(self.render_preview(cx))
                                    .children(self.render_problems(cx)),
                            ),
                    ),
            )
            .children(self.render_list_over_grid(cx))
            .children(self.render_menu(window, cx))
    }
}

/// The home folder, or `/` when `HOME` is not set.
pub(crate) fn home_folder() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

mod attention;
mod file_search;
mod menu;
mod minimized;
mod mouse;
mod sidebar;
pub(crate) use attention::start_notifications;
pub(crate) use minimized::STATUS_INTERVAL;

mod saving;

#[cfg(test)]
mod tests;
