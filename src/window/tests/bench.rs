//! The frames that `RUTA_BENCH` has the app record for `bench.sh`.

use std::time::SystemTime;

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Point,
    point,
};

use super::*;
use crate::grid::GridSize;
use crate::look::{CURSOR_BLINK, TOOLBAR_HEIGHT};
use crate::saved::{Saved, SavedTerminal, SavedWindow};
use crate::sidebar::SidebarState;

/// The lines of the frame log at `path`.
fn log_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The numbers of the `lines` of a frame log that start with `name` and a space.
fn numbers(lines: &[String], name: &str) -> Vec<f64> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .map(|number| number.parse().unwrap())
        .collect()
}

#[gpui::test]
fn the_frame_log_has_the_end_of_the_first_frame_once_and_the_time_of_each_frame(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("frame-log");
    let log = folder.join("frames");
    let before = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    cx.update(|cx| crate::bench::record_to(&log, cx).unwrap());
    let (_window, mut cx) = open_without_sidebar(&folder, cx);
    let after_first = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    let frames_at_first = log_lines(&log).len();
    press("cmd-t", &mut cx);

    let lines = log_lines(&log);
    let first = numbers(&lines, "first-frame");
    assert_eq!(first.len(), 1, "{lines:?}");
    assert!((before.as_secs_f64() - 1e-6..=after_first.as_secs_f64()).contains(&first[0]));
    let frames = numbers(&lines, "frame");
    assert_eq!(frames.len() + 1, lines.len(), "{lines:?}");
    assert!(
        lines.len() > frames_at_first,
        "a new terminal draws a frame: {lines:?}"
    );
    assert!(frames.iter().all(|&millis| millis > 0.), "{lines:?}");
}

/// The size of the window of the frame time in `bench.sh`, in logical pixels.
const BENCH_WINDOW: Size<Pixels> = Size {
    width: px(1200.),
    height: px(800.),
};

/// A screenshot window of `BENCH_WINDOW` without the sidebar, with eight terminals in two
/// columns of four, so the edge between the columns can cross most of the grid.
fn eight_terminals(folder: &Path) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let half = COLUMNS / 2;
    let height = ROWS / 4;
    let terminals = [0, half]
        .into_iter()
        .flat_map(|x| (0..4).map(move |row| rect(x, row * height, half, height)))
        .map(|rect| SavedTerminal {
            rect,
            folder: folder.to_path_buf(),
            name: None,
            shell: None,
        })
        .collect();
    let saved = Saved {
        windows: vec![SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(COLUMNS, ROWS).unwrap()),
            terminals,
            minimized: vec![],
            focused: Some(0),
            sidebar: SidebarState {
                shown: false,
                ..SidebarState::default()
            },
        }],
        ..Saved::default()
    };
    let window = saved
        .restore(
            GridSize::new(COLUMNS, ROWS).unwrap(),
            folder,
            |_| true,
            None,
        )
        .remove(0);
    open_headless_with(
        BENCH_WINDOW,
        |_| {},
        move |window_cx, cx| {
            RutaWindow::from_saved(sh(), window.restored, window.sidebar, window_cx, cx)
        },
    )
}

/// The window position of the boundary of column `column`, a quarter down the grid.
fn column_point(column: f32) -> Point<Pixels> {
    let width = f32::from(BENCH_WINDOW.width) - 2. * GAP;
    let height = f32::from(BENCH_WINDOW.height) - TOOLBAR_HEIGHT - GAP;
    point(
        px(GAP + column * width / f32::from(COLUMNS)),
        px(TOOLBAR_HEIGHT + height / 4.),
    )
}

/// Fills the screen of each of the eight terminals with colored text, as if a program had
/// printed it, so each frame paints a screenful of characters.
fn fill_with_text(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) {
    let line = concat!(
        "\x1b[31mred \x1b[32mgreen \x1b[33myellow \x1b[34mblue \x1b[35mmagenta ",
        "\x1b[36mcyan \x1b[91mbright red \x1b[92mbright green\x1b[0m and plain text\r\n",
    );
    let text = line.repeat(40);
    window
        .read_with(cx, |this, cx| {
            for id in (1..=8).map(TerminalId) {
                let view = this.terminal(id).unwrap().read(cx);
                let mut term = view.pty().term().lock();
                let mut processor: Processor<StdSyncHandler> = Processor::new();
                processor.advance(&mut *term, text.as_bytes());
            }
        })
        .unwrap();
    repaint(cx, window);
}

/// `bench.sh` runs this test in a release build and reads the frame times that it prints,
/// because the bench can't post mouse events to the app (`docs/performance.md`, Speed).
#[test]
fn dragging_an_edge_across_eight_terminals_records_a_frame_for_each_cell_that_it_moves() {
    let folder = testing::folder("frame-log-drag");
    let log = folder.join("frames");
    let (mut cx, window) = eight_terminals(&folder);
    fill_with_text(&mut cx, window);
    cx.update(|cx| crate::bench::record_to(&log, cx).unwrap());
    let middle = f32::from(COLUMNS / 2);
    let modifiers = Modifiers::default();
    // Half a cell a step, to the left side's smallest width, to the right side's and back.
    let path: Vec<f32> = [(middle, 4.), (4., 20.), (20., middle)]
        .into_iter()
        .flat_map(|(from, to)| {
            let steps = ((to - from).abs() * 2.) as u16;
            (1..=steps).map(move |step| from + (to - from) * f32::from(step) / f32::from(steps))
        })
        .collect();
    let start = column_point(middle);
    send(
        &mut cx,
        window,
        PlatformInput::MouseMove(MouseMoveEvent {
            position: start,
            pressed_button: None,
            modifiers,
        }),
    );
    send(
        &mut cx,
        window,
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: start,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
    );
    let mut narrowest = COLUMNS;
    for &column in &path {
        let position = column_point(column);
        send(
            &mut cx,
            window,
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers,
            }),
        );
        let width = window
            .read_with(&cx, |this, _| {
                this.arrangement().grid().rect(TerminalId(1)).unwrap().width
            })
            .unwrap();
        narrowest = narrowest.min(width);
    }
    send(
        &mut cx,
        window,
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: start,
            modifiers,
            click_count: 1,
        }),
    );

    let lines = log_lines(&log);
    for line in &lines {
        println!("{line}");
    }
    let frames = numbers(&lines, "frame").len();
    assert_eq!(narrowest, 4, "the edge crossed the grid");
    // Each step is half a cell. A move within a cell changes nothing on screen, so it may draw
    // no frame.
    let cells = path.len() / 2;
    assert!(frames >= cells, "{frames} frames for {cells} cells");
}

/// How many times each of the eight terminals has laid out its text for a paint.
fn paints(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> Vec<usize> {
    window
        .read_with(cx, |this, cx| {
            (1..=8)
                .map(|id| this.terminal(TerminalId(id)).unwrap().read(cx).paints())
                .collect()
        })
        .unwrap()
}

/// How many times each of the eight terminals has learned of output of its shell.
fn outputs(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> Vec<usize> {
    window
        .read_with(cx, |this, cx| {
            (1..=8)
                .map(|id| this.terminal(TerminalId(id)).unwrap().read(cx).outputs())
                .collect()
        })
        .unwrap()
}

/// The eight terminals of `eight_terminals` in a folder named `name`, with the config file's
/// `config`, once every shell shows its prompt.
fn settled_eight_terminals(
    name: &str,
    config: &str,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let (mut cx, window) = eight_terminals(&testing::folder(name));
    cx.update(|cx| settings::apply(Config::parse(config, Platform::current()), cx));
    wait_until(
        "every shell shows its prompt",
        &mut cx,
        window,
        |this, cx| {
            (1..=8).all(|id| {
                let view = this.terminal(TerminalId(id)).unwrap().read(cx);
                let term = view.pty().term().lock();
                term.renderable_content()
                    .display_iter
                    .any(|cell| cell.c == '$')
            })
        },
    );
    (cx, window)
}

/// Number 4 with `cursor.blink = true` (`docs/performance.md`, Speed): a frame of the blink
/// reuses the last paint of the terminals whose cursor doesn't blink.
#[test]
fn a_phase_of_the_blink_paints_only_the_terminal_whose_cursor_blinks() {
    let (mut cx, window) = settled_eight_terminals("blink-paints", "[cursor]\nblink = true\n");
    let focused = window
        .read_with(&cx, |this, _| this.arrangement().focused().unwrap())
        .unwrap();
    let expected: Vec<usize> = (1..=8)
        .map(|id| usize::from(TerminalId(id) == focused))
        .collect();

    // A shell may answer the resize of the first paint after its prompt shows, and the output
    // paints its terminal in whatever phase it arrives, so the test measures a phase in which
    // no shell printed.
    for _ in 0..20 {
        let before = paints(&mut cx, window);
        let outputs_before = outputs(&mut cx, window);
        cx.advance_clock(CURSOR_BLINK);
        cx.run_until_parked();
        if outputs(&mut cx, window) == outputs_before {
            let after = paints(&mut cx, window);
            let painted: Vec<usize> = after.iter().zip(&before).map(|(a, b)| a - b).collect();
            assert_eq!(painted, expected);
            return;
        }
    }
    panic!("a shell printed in each of 20 phases of the blink");
}

/// A terminal that reuses its last paint draws again when the config file changes its theme,
/// without the forced redraw of the screenshot tests.
#[test]
fn a_theme_from_the_config_file_paints_every_terminal_again() {
    let (mut cx, window) = settled_eight_terminals("theme-paints", "");
    let before = paints(&mut cx, window);
    cx.update(|cx| {
        let text = "[theme]\nlight = \"Solarized\"\ndark = \"Dracula\"\n";
        settings::apply(Config::parse(text, Platform::current()), cx);
    });
    // The platform draws a window that is marked for drawing at its next frame. The test
    // platform draws one when the window is updated.
    cx.update_window(window.into(), |_, _, _| {}).unwrap();
    cx.run_until_parked();
    let after = paints(&mut cx, window);

    let painted: Vec<bool> = after.iter().zip(&before).map(|(a, b)| a > b).collect();
    assert_eq!(painted, [true; 8]);
}
