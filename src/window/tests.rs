//! The window tests drive a window the way a person does, with keys, clicks and drags, and
//! each terminal runs a real `/bin/sh`. This module holds the builders, the reads and the
//! screenshot helpers that the tests in `tests/` share. A screenshot test paints a window
//! with GPUI's headless renderer at scale 2 and reads pixels from the frame.

use std::ops::Range;
use std::sync::Arc;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, Rgb, StdSyncHandler};
use gpui::{
    Action, HeadlessAppContext, PlatformInput, Size, TestAppContext, VisualTestContext,
    WindowAppearance, WindowHandle, size,
};
use image::RgbaImage;

use super::sidebar::FOLDER_INTERVAL;
use super::*;
use crate::actions::{CommandPalette, Focus, NewTerminal, Resize};
use crate::command::Platform;
use crate::config::{COLUMNS, Config, ROWS};
use crate::grid::Rect;
use crate::grid::tests::rect;
use crate::preview::{Preview, Search};
use crate::shell_host::Listener;
use crate::shell_host_connection::connect_to_test_host;
use crate::sidebar::Entry;
use crate::status::TitledTerminal;
use crate::testing::{self, png, sh};

mod at_a_line;
mod attention;
mod bench;
mod beside;
mod box_places;
mod boxes;
mod choose_theme;
mod claude_notifications;
mod click;
mod config;
mod cursor;
mod exit_status;
mod fields;
mod file_rows;
mod font_size;
mod images;
mod joining_characters;
mod keys_bar;
mod ligatures;
mod links;
mod list_wheel;
mod markdown;
mod menu;
mod minimized;
mod mouse;
mod other_boxes;
mod over_window;
mod palette;
mod palette_box;
mod palette_files;
mod panel_width;
mod preview_search;
mod reload;
mod reopen;
mod restored;
mod search;
mod search_in_files;
mod settings_scope;
mod sheet;
mod shelf;
#[cfg(target_os = "macos")]
mod shots;
mod sidebar;
mod sidebar_edges;
mod sidebar_rows;
mod sidebar_width;
mod system;
mod terminals;
mod text_lines;
mod text_menu;
mod text_preview;
mod toolbar;
mod updates;
mod welcome;
mod zoom;

/// Opens a window in `folder` with the default settings.
fn open(folder: &Path, cx: &mut TestAppContext) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    open_with(folder, |this, _| this, cx)
}

/// Opens a window in `folder` with the default settings and the sidebar hidden, so the grid
/// takes the whole width.
fn open_without_sidebar(
    folder: &Path,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    open_with(folder, RutaWindow::without_sidebar, cx)
}

fn open_with(
    folder: &Path,
    finish: impl FnOnce(RutaWindow, &mut Context<RutaWindow>) -> RutaWindow + 'static,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    open_running(folder, sh(), "", finish, cx)
}

/// Opens a window in `folder` with the settings of the config file `config`, whose first
/// terminal runs `shell`.
fn open_running(
    folder: &Path,
    shell: Shell,
    config: &str,
    finish: impl FnOnce(RutaWindow, &mut Context<RutaWindow>) -> RutaWindow + 'static,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx) = open_unsettled(folder, shell, config, finish, cx);
    cx.run_until_parked();
    (window, cx)
}

/// `open_running` without waiting for what the new window starts, such as the sidebar's search
/// for the folder.
fn open_unsettled(
    folder: &Path,
    shell: Shell,
    config: &str,
    finish: impl FnOnce(RutaWindow, &mut Context<RutaWindow>) -> RutaWindow + 'static,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        settings::apply(Config::parse(config, Platform::current()), cx);
        start_notifications(cx);
        connect_to_test_host(cx);
    });
    let window = cx
        .update(|cx| {
            cx.open_window(gpui::WindowOptions::default(), |window, cx| {
                cx.new(|cx| {
                    let this = RutaWindow::new(shell, folder, window, cx);
                    finish(this, cx)
                })
            })
        })
        .unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx);
    (window, cx)
}

/// Runs the app until a condition that a shell, git or a file watcher makes true holds. The
/// clock moves too, so the folder and status polls and the reload of the config file fire.
fn wait_for(
    what: &str,
    cx: &mut VisualTestContext,
    mut condition: impl FnMut(&mut VisualTestContext) -> bool,
) {
    testing::wait_for(what, || {
        cx.executor().advance_clock(FOLDER_INTERVAL);
        cx.run_until_parked();
        condition(cx)
    });
}

/// Applies a config file's text as if the file had just changed.
fn change_config(text: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| settings::apply(Config::parse(text, Platform::current()), cx));
    cx.run_until_parked();
}

/// Applies the defaults with the fields that `change` sets, as if the config file had just
/// changed to set them.
fn apply_config_with(change: impl FnOnce(&mut Config), cx: &mut VisualTestContext) {
    let mut config = Config::defaults(Platform::current());
    change(&mut config);
    cx.update(|_, cx| settings::apply(Ok(config), cx));
    cx.run_until_parked();
}

/// The lines of the problems box over the bottom of the grid.
fn problems(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, _| this.problem_lines())
        .unwrap()
}

/// The headings of the problems box, in the order it shows them.
fn problem_headings(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, _| this.problem_headings())
        .unwrap()
}

/// Presses `keys` and waits until the window has handled them.
fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys(keys));
    cx.run_until_parked();
}

/// The title of terminal `id`.
fn title(window: &WindowHandle<RutaWindow>, id: TerminalId, cx: &mut VisualTestContext) -> String {
    window
        .read_with(cx, |this, _| this.status(id).unwrap().title().to_string())
        .unwrap()
}

/// The title and the text of the dialog that "About Ruta" shows.
fn about_dialog() -> (String, String) {
    (
        crate::APP_NAME.into(),
        format!("Version {}", env!("CARGO_PKG_VERSION")),
    )
}

/// Types a line key by key into the view that has the keyboard and presses Enter, so the
/// window handles and draws each character. Tests that don't check single keys use
/// `testing::type_line_at_once`.
fn type_line(line: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(line);
    cx.simulate_keystrokes(&crate::test_keys("enter"));
}

/// Runs `cat -v` with echo and line editing off, so the terminal driver passes every byte to
/// it untouched, and waits until `stty` has switched them off. Keys typed before that would
/// still go through the line editing. `sh -c` runs the commands without job control, because
/// under load the shell's job control may fail to make a new process group and print an error.
fn start_cat(window: &WindowHandle<RutaWindow>, id: TerminalId, cx: &mut VisualTestContext) {
    testing::type_line_at_once(
        "sh -c 'stty -echo -icanon; echo cat-$((6*7)); exec cat -v'",
        cx,
    );
    wait_for("stty turns off echo and line editing", cx, |cx| {
        screen_text(window, id, cx).contains("cat-42")
    });
}

/// Ends the shell of terminal `id` as if the user typed `exit` in it, also when the terminal
/// doesn't have the keyboard.
fn exit_shell(window: &WindowHandle<RutaWindow>, id: TerminalId, cx: &mut VisualTestContext) {
    write_to_shell(window, id, b"exit\r", cx);
}

/// Writes `bytes` to the shell of terminal `id`, as if the user typed them, also when the
/// terminal doesn't have the keyboard.
fn write_to_shell(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    bytes: &'static [u8],
    cx: &mut VisualTestContext,
) {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).pty().write(bytes);
        })
        .unwrap();
}

/// The columns and rows of text that terminal `id` has.
fn columns_and_rows(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> (usize, usize) {
    read_term(window, id, cx, |term| (term.columns(), term.screen_lines()))
}

/// The terminals on the grid with their rectangles.
fn rects(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<(TerminalId, Rect)> {
    window
        .read_with(cx, |this, _| {
            this.arrangement().grid().terminals().collect()
        })
        .unwrap()
}

/// Moves the pointer to `position` and clicks the left button there `count` times in a row, as a
/// double or triple click arrives.
fn click_at(position: gpui::Point<Pixels>, count: usize, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, None, gpui::Modifiers::default());
    for click_count in 1..=count {
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            modifiers: gpui::Modifiers::default(),
            button: gpui::MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_mouse_up(
            position,
            gpui::MouseButton::Left,
            gpui::Modifiers::default(),
        );
    }
    cx.run_until_parked();
}

/// Clicks the middle of the element whose debug selector is `selector` `count` times in a row.
fn click(selector: &'static str, count: usize, cx: &mut VisualTestContext) {
    let position = bounds(selector, cx).center();
    click_at(position, count, cx);
}

/// Clicks the sidebar's `entry` while the preview stays open, which gives the sidebar the
/// keyboard, and leaves the preview over the window. The sidebar under the veil takes no click,
/// so the preview moves beside the grid for the click, and a window too narrow for the panel
/// sends it back over the window, which leaves the keyboard in the sidebar (`docs/design.md`,
/// Keyboard). The window must have room beside the grid, and it is 700 wide after.
fn click_sidebar_under_the_preview(entry: &'static str, cx: &mut VisualTestContext) {
    cx.dispatch_action(crate::actions::ShowPreviewBeside);
    bounds("preview-panel", cx);
    click(entry, 1, cx);
    let height = cx.update(|window, _| window.viewport_size().height);
    cx.simulate_resize(size(px(700.), height));
    bounds("preview-sheet", cx);
}

/// The bounds of the element whose debug selector is `selector`, once the window has drawn.
fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> gpui::Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// The bounds of the title row of terminal `id`.
fn title_bounds(id: TerminalId, cx: &mut VisualTestContext) -> gpui::Bounds<Pixels> {
    // GPUI keeps a debug selector for the whole test, so the name lives as long.
    bounds(format!("title-{}", id.0).leak(), cx)
}

/// The focused terminal. The tests that call this have a terminal on the grid.
fn focused(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> TerminalId {
    window
        .read_with(cx, |this, _| this.arrangement().focused())
        .unwrap()
        .unwrap()
}

/// The box of the focused terminal as the window draws it. In a window with one terminal it is
/// the grid as it shows, which lies a gap inside the grid's element at each side.
fn focused_box(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> gpui::Bounds<Pixels> {
    let id = focused(window, cx);
    bounds(format!("terminal-{}: focused", id.0).leak(), cx)
}

/// The folder of terminal `id`.
fn folder_of(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).pty().folder()
        })
        .unwrap()
}

fn minimized(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<TitledTerminal> {
    window
        .read_with(cx, |this, _| this.arrangement().minimized_terminals())
        .unwrap()
}

/// Whether the terminal's view has the keyboard.
fn has_keyboard(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> bool {
    window
        .update(cx, |this, window, cx| {
            this.terminal(id)
                .unwrap()
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        })
        .unwrap()
}

fn sidebar_has_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |this, window, cx| this.sidebar_has_keyboard(window, cx))
        .unwrap()
}

/// The entries of the sidebar's current view, as `<area> <path>` for a change and the path for
/// a file.
fn entries(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            let sidebar = this.sidebar(cx);
            sidebar
                .entries()
                .iter()
                .map(|entry| match entry {
                    Entry::Change(change) => {
                        format!("{:?} {}", change.area, change.path.display())
                    }
                    Entry::File { file, .. } => file.path.display().to_string(),
                })
                .collect()
        })
        .unwrap()
}

/// The selected entry of the sidebar's current view, as `entries` writes it.
fn selected(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    let index = window
        .read_with(cx, |this, cx| this.sidebar(cx).selected())
        .unwrap()?;
    entries(window, cx).get(index).cloned()
}

/// Whether the preview or a part of it, such as its search, has the keyboard.
fn preview_has_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |this, window, cx| this.preview_has_keyboard(window, cx))
        .unwrap()
}

/// The search of the text preview, or `None` without a text preview.
fn search(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<Search> {
    window
        .read_with(cx, |this, cx| {
            this.preview().and_then(|view| view.read(cx).search(cx))
        })
        .unwrap()
}

fn palette_is_open(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, _| this.palette().is_some())
        .unwrap()
}

/// The selected row of the open palette's settings, or `None` while the palette is closed or
/// another row is selected.
fn selected_setting(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<crate::settings_scope::Row> {
    window
        .read_with(cx, |this, cx| {
            this.palette()
                .and_then(|view| view.read(cx).palette().selected_setting())
        })
        .unwrap()
}

/// Whether the palette is open on the scope Settings.
fn settings_are_open(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, cx| {
            this.palette().is_some_and(|view| {
                view.read(cx).palette().scope() == crate::palette::Scope::Settings
            })
        })
        .unwrap()
}

/// Whether the palette, or a part of it such as its query, has the keyboard.
fn palette_has_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |this, window, cx| {
            this.palette()
                .is_some_and(|view| view.read(cx).focus_handle(cx).contains_focused(window, cx))
        })
        .unwrap()
}

/// The labels of the palette's entries.
fn palette_labels(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .matches()
                .iter()
                .map(|entry| entry.label.clone())
                .collect()
        })
        .unwrap()
}

/// What `read` returns from the state of terminal `id`: its screen, scrollback, selection
/// and modes.
fn read_term<T>(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&Term<Listener>) -> T,
) -> T {
    window
        .read_with(cx, |this, cx| {
            read(&this.terminal(id).unwrap().read(cx).pty().term().lock())
        })
        .unwrap()
}

/// The text on the terminal's screen, line after line with no line breaks.
fn screen_text(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> String {
    read_term(window, id, cx, |term| {
        term.renderable_content()
            .display_iter
            .map(|cell| cell.c)
            .collect()
    })
}

/// `macos` on macOS and `linux` elsewhere, for a key or a key label that differs by platform.
fn label(macos: &str, linux: &str) -> String {
    if cfg!(target_os = "macos") {
        macos
    } else {
        linux
    }
    .into()
}

/// The preview once it has loaded, or `None` while it is closed or loading.
fn preview(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<Preview> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).content(cx).preview().cloned())
        })
        .unwrap()
}

/// A window of `window_size` with the sidebar hidden, showing `file` with `bytes`, the one
/// file of its folder, in the preview. Returns the file's path too.
fn window_with_file(
    name: &str,
    file: &str,
    bytes: &[u8],
    window_size: Size<Pixels>,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(name, &[]);
    testing::write_bytes(&repo, file, bytes);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(window_size);
    open_from_file_search(&window, &mut cx);
    (window, cx, repo.join(file))
}

/// Opens the one file of the window's folder from the file search.
fn open_from_file_search(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the file search finds the file", cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.file_search(cx)
                    .is_some_and(|search| search.matches().count() == 1)
            })
            .unwrap()
    });
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the file loads", cx, |cx| preview(window, cx).is_some());
}

/// The device pixels per logical pixel of a screenshot.
const SCALE: f32 = 2.;

/// A window of 480 by 240 logical pixels in `folder` for screenshots, with the sidebar
/// hidden. It reports the light appearance.
fn screenshot_window(folder: &Path) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    open_headless(
        folder,
        size(px(480.), px(240.)),
        RutaWindow::without_sidebar,
    )
}

/// A window of 720 by 360 logical pixels in `folder` for screenshots, with the sidebar. It
/// reports the light appearance.
fn screenshot_window_with_sidebar(folder: &Path) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    open_headless(folder, size(px(720.), px(360.)), |this, _| this)
}

/// Where the palette's box starts in the window of `screenshot_window_with_sidebar`: 580 wide
/// on the window's middle at 360, or on macOS 552 wide, 8 after the window buttons that end at
/// 76.
fn palette_left_with_sidebar() -> f32 {
    if cfg!(target_os = "macos") { 84. } else { 70. }
}

fn open_headless(
    folder: &Path,
    window_size: Size<Pixels>,
    finish: impl FnOnce(RutaWindow, &mut Context<RutaWindow>) -> RutaWindow + 'static,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    open_headless_with(
        window_size,
        |_| {},
        |window, cx| {
            let this = RutaWindow::new(sh(), folder, window, cx);
            finish(this, cx)
        },
    )
}

/// A window of `window_size` for screenshots that `build` makes, after `prepare` has set up the
/// app. It reports the light appearance.
fn open_headless_with(
    window_size: Size<Pixels>,
    prepare: impl FnOnce(&mut App),
    build: impl FnOnce(&mut Window, &mut Context<RutaWindow>) -> RutaWindow,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let mut cx = HeadlessAppContext::with_platform(
        crate::test_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.allow_parking();
    cx.update(|cx| {
        settings::apply(Ok(Config::defaults(Platform::current())), cx);
        connect_to_test_host(cx);
        prepare(cx);
    });
    let window = cx
        .open_window(window_size, |window, cx| cx.new(|cx| build(window, cx)))
        .unwrap();
    cx.run_until_parked();
    (cx, window)
}

/// Switches the window to the light or the dark `appearance`.
fn follow_appearance(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    appearance: WindowAppearance,
) {
    cx.update_window(window.into(), |_, _, cx| {
        look::follow_appearance(appearance, cx);
        cx.refresh_windows();
    })
    .unwrap();
}

/// The dark appearance if `dark` holds, and the light one otherwise.
fn appearance(dark: bool) -> WindowAppearance {
    if dark {
        WindowAppearance::Dark
    } else {
        WindowAppearance::Light
    }
}

/// One of the four looks of the details audit: light or dark, at a font size.
#[derive(Clone, Copy, Debug)]
struct Look {
    dark: bool,
    /// The change of the font size from the default 12.
    font_size_change: i32,
}

/// Light and dark, at the default font size and at 16, a change of 4.
const LOOKS: [Look; 4] = [
    Look {
        dark: false,
        font_size_change: 0,
    },
    Look {
        dark: true,
        font_size_change: 0,
    },
    Look {
        dark: false,
        font_size_change: 4,
    },
    Look {
        dark: true,
        font_size_change: 4,
    },
];

/// Switches a screenshot window to `look` and paints it again.
fn set_look(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, look: Look) {
    follow_appearance(cx, window, appearance(look.dark));
    cx.update(|cx| settings::set_font_size_change(look.font_size_change, cx));
    repaint(cx, window);
}

fn dispatch(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, action: impl Action) {
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_action(Box::new(action), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Sends an input event to a screenshot window, as the platform does, and runs what it starts.
fn send(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, event: PlatformInput) {
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_event(event, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Types `text` into the field of a screenshot window that has the keyboard.
fn type_field(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, text: &str) {
    for character in text.chars() {
        let key = character.to_string();
        let keystroke = gpui::Keystroke {
            modifiers: gpui::Modifiers::default(),
            key: key.clone(),
            key_char: Some(key),
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
}

/// Runs a screenshot window until a condition that a shell, git or a loading preview makes
/// true holds, and paints it again. The clock moves too, so the folder and status polls fire.
fn wait_until(
    what: &str,
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    mut condition: impl FnMut(&RutaWindow, &App) -> bool,
) {
    testing::wait_for(what, || {
        cx.advance_clock(FOLDER_INTERVAL);
        cx.run_until_parked();
        window
            .read_with(cx, |this, cx| condition(this, cx))
            .unwrap()
    });
    repaint(cx, window);
}

/// Paints the window again. A screenshot shows the last painted frame, and a shell's output
/// reaches the terminal's screen on the PTY's thread before the window learns of it, so a
/// condition can hold on a screen that no frame shows yet.
fn repaint(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) {
    cx.update_window(window.into(), |_, window, _| window.refresh())
        .unwrap();
    cx.run_until_parked();
}

fn screenshot(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> RgbaImage {
    cx.capture_screenshot(window.into()).unwrap()
}

/// The device pixels of `range`, given in logical pixels.
fn device(range: &Range<f32>) -> Range<u32> {
    (range.start * SCALE) as u32..(range.end * SCALE) as u32
}

/// The logical heights of the row of device pixels at `y`.
fn row(y: f32) -> Range<f32> {
    y..y + 1. / SCALE
}

/// How many pixels that pass `test` lie in a rectangle given in logical pixels.
fn count(image: &RgbaImage, xs: Range<f32>, ys: Range<f32>, test: impl Fn(Rgb) -> bool) -> usize {
    let (xs, ys) = (device(&xs), device(&ys));
    ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b, _] = image.get_pixel(x, y).0;
            test(Rgb { r, g, b })
        })
        .count()
}

/// Whether a pixel that passes `test` lies in a rectangle given in logical pixels.
fn area_has(image: &RgbaImage, xs: Range<f32>, ys: Range<f32>, test: impl Fn(Rgb) -> bool) -> bool {
    count(image, xs, ys, test) > 0
}

/// Whether every pixel in a rectangle given in logical pixels has the color.
fn area_is(image: &RgbaImage, xs: Range<f32>, ys: Range<f32>, color: Rgb) -> bool {
    !area_has(image, xs, ys, |pixel| pixel != color)
}

/// The test of `count` and `area_has` for one color.
fn is(color: Rgb) -> impl Fn(Rgb) -> bool {
    move |pixel| pixel == color
}

/// The test of `count` and `area_has` for a color and the colors within a step of rounding of
/// it.
fn near(color: gpui::Rgba) -> impl Fn(Rgb) -> bool {
    let color = rgb(color);
    move |pixel: Rgb| {
        pixel.r.abs_diff(color.r) <= 2
            && pixel.g.abs_diff(color.g) <= 2
            && pixel.b.abs_diff(color.b) <= 2
    }
}

/// How far a pixel's channels lie from a color's, summed.
fn distance(pixel: Rgb, color: Rgb) -> u32 {
    u32::from(pixel.r.abs_diff(color.r))
        + u32::from(pixel.g.abs_diff(color.g))
        + u32::from(pixel.b.abs_diff(color.b))
}

/// How far a pixel lies from the background, by `distance`, for it to count as ink.
const INK: u32 = 150;

/// The test of `area_has` and `extent_where` for ink on `background`.
fn ink_on(background: Rgb) -> impl Fn(Rgb) -> bool {
    move |pixel| distance(pixel, background) > INK
}

/// An end of a text: its start or its end.
#[derive(Clone, Copy)]
enum End {
    Start,
    End,
}

/// Whether the half character at one end of the text drawn on `background` in a rectangle given
/// in logical pixels is an ellipsis. The dots of an ellipsis sit on the baseline, so they hold
/// ink only low in the text's height, where a letter reaches higher.
fn ellipsis_at(
    image: &RgbaImage,
    end: End,
    xs: Range<f32>,
    ys: Range<f32>,
    character: f32,
    background: Rgb,
) -> bool {
    let (columns, rows) = extent_where(image, xs, ys.clone(), ink_on(background));
    let (left, right) = (columns.start as f32 / SCALE, columns.end as f32 / SCALE);
    let half = character / 2.;
    let xs = match end {
        End::Start => left..left + half,
        End::End => right - half..right,
    };
    let (_, dots) = extent_where(image, xs, ys, ink_on(background));
    let text_height = rows.end - rows.start;
    let middle = rows.start + text_height / 2;
    (dots.end - dots.start) * 4 <= text_height && dots.start > middle
}

/// The color of a pixel that GPUI paints in `color`.
fn rgb(color: impl Into<gpui::Rgba>) -> Rgb {
    let color = color.into();
    let channel = |value: f32| (value * 255.).round() as u8;
    Rgb {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
    }
}

/// Writes `bytes` into the focused terminal's screen as if its program had printed them, once
/// the shell has printed its prompt and answered the resize of the first paint, and paints the
/// window again.
fn print(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, bytes: &str) {
    wait_until("a prompt", cx, window, |this, cx| {
        let id = this.arrangement().focused().unwrap();
        let view = this.terminal(id).unwrap().read(cx);
        let term = view.pty().term().lock();
        term.renderable_content()
            .display_iter
            .any(|cell| !cell.c.is_whitespace())
    });
    // bash draws its prompt again when its PTY is resized, which clears the cursor's line. It
    // does so before it reads a key typed after the resize, so once a key and its erase are
    // echoed, the answer can't land on the bytes.
    type_into_shell(cx, window, b"x", "the shell echoes a key", |before| {
        before == 'x'
    });
    type_into_shell(cx, window, b"\x7f", "the shell erases the key", |before| {
        before != 'x'
    });
    window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let view = this.terminal(id).unwrap().read(cx);
            let mut term = view.pty().term().lock();
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            processor.advance(&mut *term, bytes.as_bytes());
        })
        .unwrap();
    repaint(cx, window);
}

/// Writes `key` to the focused terminal's shell as if it were typed, and waits until the
/// character before the cursor passes `echoed`.
fn type_into_shell(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    key: &'static [u8],
    what: &str,
    echoed: impl Fn(char) -> bool,
) {
    window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            this.terminal(id).unwrap().read(cx).pty().write(key);
        })
        .unwrap();
    wait_until(what, cx, window, |this, cx| {
        let id = this.arrangement().focused().unwrap();
        let view = this.terminal(id).unwrap().read(cx);
        let term = view.pty().term().lock();
        let cursor = term.grid().cursor.point;
        cursor.column.0 > 0 && echoed(term.grid()[cursor.line][cursor.column - 1].c)
    });
}

/// The smallest rectangle of device pixels, as ranges of x and y, that holds every pixel of
/// the color.
fn extent(image: &RgbaImage, color: Rgb) -> (Range<u32>, Range<u32>) {
    let width = image.width() as f32 / SCALE;
    let height = image.height() as f32 / SCALE;
    extent_where(image, 0.0..width, 0.0..height, is(color))
}

/// The smallest rectangle of device pixels, as ranges of x and y, that holds every pixel in a
/// rectangle given in logical pixels that passes `test`.
fn extent_where(
    image: &RgbaImage,
    xs: Range<f32>,
    ys: Range<f32>,
    test: impl Fn(Rgb) -> bool,
) -> (Range<u32>, Range<u32>) {
    let (xs, ys) = (device(&xs), device(&ys));
    let pixels: Vec<(u32, u32)> = ys
        .flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b, _] = image.get_pixel(x, y).0;
            test(Rgb { r, g, b })
        })
        .collect();
    let xs = pixels.iter().map(|&(x, _)| x);
    let ys = pixels.iter().map(|&(_, y)| y);
    (
        xs.clone().min().unwrap()..xs.max().unwrap() + 1,
        ys.clone().min().unwrap()..ys.max().unwrap() + 1,
    )
}

/// Writes the frame as a PPM file into the folder in `RUTA_DUMP`, if it is set, so a person
/// can look at what the assertions check. `sips -s format png -Z 1280 <file>.ppm --out <file>.png`
/// converts it. The `-Z 1280` matters when an agent reads the PNG: a frame at scale 2 is about
/// 2400 px wide, and each read of one adds 400 to 700 KB to the agent's context.
fn dump(image: &RgbaImage, name: &str) {
    let Some(folder) = std::env::var_os("RUTA_DUMP") else {
        return;
    };
    let mut out = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
    for pixel in image.pixels() {
        out.extend_from_slice(&pixel.0[..3]);
    }
    std::fs::write(Path::new(&folder).join(format!("{name}.ppm")), out).unwrap();
}
