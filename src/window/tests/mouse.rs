//! The mouse in a window: edge drags, title drags, the Shelf, clicks and drags inside
//! a terminal's text, the edge scroll of a drag past the text, the first click on a terminal that isn't focused, the middle click that pastes the primary selection on Linux, and files and sidebar
//! entries dropped on a terminal.

use gpui::{ExternalPaths, FileDropEvent, Modifiers, MouseButton, Point, TestAppContext, point};

use super::terminals::sidebar_folder;
use super::*;
use crate::look::{TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT};
use crate::mouse::EDGE_SCROLL_INTERVAL;

fn rect_of(window: &WindowHandle<RutaWindow>, id: TerminalId, cx: &mut VisualTestContext) -> Rect {
    window
        .read_with(cx, |this, _| this.arrangement().grid().rect(id))
        .unwrap()
        .unwrap()
}

/// The window position of a cell boundary: column `column` and row `row` of the grid, which
/// starts a gap above the toolbar's bottom and has a gap on its other three sides.
fn grid_point(column: f32, row: f32, cx: &mut VisualTestContext) -> Point<Pixels> {
    let size = cx.update(|window, _| window.viewport_size());
    let width = f32::from(size.width) - 2. * GAP;
    let top = TOOLBAR_HEIGHT - GAP;
    let height = f32::from(size.height) - top - GAP;
    point(
        px(GAP + column * width / f32::from(COLUMNS)),
        px(top + row * height / f32::from(ROWS)),
    )
}

/// The height of a line of text: the font size of 12 times the line height of 1.5.
const LINE: f32 = 18.;

/// A window position in the text of the terminal in the grid's top left corner: `x` pixels
/// into line `line`, counted from 0.
pub(super) fn text_point(x: f32, line: f32) -> Point<Pixels> {
    // The grid's gap and the terminal's gap, then the padding or the title row. The first
    // terminal starts at the toolbar's bottom.
    let left = 2. * GAP + PADDING;
    let top = TOOLBAR_HEIGHT + TITLE_ROW_HEIGHT;
    point(px(left + x), px(top + (line + 0.5) * LINE))
}

pub(super) fn drag(
    from: Point<Pixels>,
    to: Point<Pixels>,
    modifiers: Modifiers,
    cx: &mut VisualTestContext,
) {
    cx.simulate_mouse_move(from, None, modifiers);
    cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
    let steps = 4;
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        let position = from + (to - from) * t;
        cx.simulate_mouse_move(position, MouseButton::Left, modifiers);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
    cx.run_until_parked();
}

pub(super) fn selection(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Option<String> {
    read_term(window, id, cx, Term::selection_to_string)
}

#[gpui::test]
fn dragging_a_shared_edge_moves_it_to_the_nearest_cell_boundary(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("edge"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    let left = focused(&window, &mut cx);

    let from = grid_point(12., 6., &mut cx);
    let to = grid_point(16.3, 9., &mut cx);
    drag(from, to, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, left, &mut cx), rect(0, 0, 16, 12));
    assert_eq!(rect_of(&window, right, &mut cx), rect(16, 0, 8, 12));

    // Past the smallest size the edge stops at it.
    let from = grid_point(16., 3., &mut cx);
    let to = grid_point(23.6, 3., &mut cx);
    drag(from, to, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, left, &mut cx), rect(0, 0, 20, 12));
    assert_eq!(rect_of(&window, right, &mut cx), rect(20, 0, 4, 12));
}

/// A press within 5 pixels of the middle of the space between two terminals grabs their edge,
/// and a press further away lands in a terminal (`docs/design.md`, Look).
#[gpui::test]
fn a_press_grabs_the_edge_between_two_terminals_within_5_pixels_on_each_side(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("edge-reach"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    let edge = grid_point(12., 6., &mut cx);
    let to = grid_point(16., 6., &mut cx);
    for side in [-1., 1.] {
        let beyond = edge + point(px(side * 5.5), px(0.));
        drag(beyond, to, Modifiers::default(), &mut cx);
        assert_eq!(
            rect_of(&window, right, &mut cx),
            rect(12, 0, 12, 12),
            "{side}"
        );
    }
    let within = edge + point(px(4.5), px(0.));
    drag(within, to, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, right, &mut cx), rect(16, 0, 8, 12));
}

/// A release outside the window may never reach it.
#[gpui::test]
fn a_move_with_no_button_down_ends_a_drag_whose_release_the_window_missed(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("edge-missed-release"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    let none = Modifiers::default();

    let from = grid_point(12., 6., &mut cx);
    let to = grid_point(16., 6., &mut cx);
    let back = grid_point(8., 6., &mut cx);
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    assert_eq!(rect_of(&window, right, &mut cx), rect(16, 0, 8, 12));

    cx.simulate_mouse_move(back, None, none);
    cx.run_until_parked();
    assert_eq!(rect_of(&window, right, &mut cx), rect(16, 0, 8, 12));
    let dragging = window.read_with(&cx, |this, _| this.is_dragging()).unwrap();
    assert!(!dragging);

    cx.simulate_mouse_move(back, MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(rect_of(&window, right, &mut cx), rect(16, 0, 8, 12));
}

#[gpui::test]
fn dragging_a_title_onto_another_terminal_swaps_the_two(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("title"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    let left = focused(&window, &mut cx);
    // Different widths show that the rectangles move and not only the ids.
    cx.simulate_keystrokes(&crate::test_keys("cmd-ctrl-right cmd-ctrl-right"));
    let left_rect = rect_of(&window, left, &mut cx);
    let right_rect = rect_of(&window, right, &mut cx);
    assert_eq!(left_rect, rect(0, 0, 14, 12));

    // The title row is the top of the terminal, inside its gap.
    let title = grid_point(4., 0., &mut cx) + point(px(0.), px(GAP + TITLE_ROW_HEIGHT / 2.));
    let target = grid_point(20., 6., &mut cx);
    drag(title, target, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, left, &mut cx), right_rect);
    assert_eq!(rect_of(&window, right, &mut cx), left_rect);
    assert_eq!(focused(&window, &mut cx), left);
    assert!(has_keyboard(&window, left, &mut cx));
}

#[gpui::test]
fn a_press_on_a_title_gives_its_terminal_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx, left) = two_terminals("title-press", cx);
    let title = grid_point(4., 0., &mut cx) + point(px(0.), px(GAP + TITLE_ROW_HEIGHT / 2.));
    cx.simulate_click(title, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(focused(&window, &mut cx), left);
    assert!(has_keyboard(&window, left, &mut cx));

    testing::type_line_at_once("clear; echo title-$((6*7))", &mut cx);
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, left, cx).starts_with("title-42")
    });
}

#[gpui::test]
fn a_title_dropped_on_its_own_terminal_changes_nothing(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("title-self"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    let before = rect_of(&window, right, &mut cx);
    let title = grid_point(16., 0., &mut cx) + point(px(0.), px(GAP + TITLE_ROW_HEIGHT / 2.));
    let inside = grid_point(18., 8., &mut cx);
    drag(title, inside, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, right, &mut cx), before);
}

#[gpui::test]
fn clicking_a_minimized_terminal_restores_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("chip"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    let rect = rect_of(&window, second, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert!(
        window
            .read_with(&cx, |this, _| this
                .arrangement()
                .grid()
                .rect(second)
                .is_none())
            .unwrap()
    );

    let entry = cx.debug_bounds("minimized-0").unwrap();
    cx.simulate_click(entry.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(rect_of(&window, second, &mut cx), rect);
    assert_eq!(focused(&window, &mut cx), second);
}

#[gpui::test]
fn a_drag_that_starts_in_the_text_selects_even_across_an_edge(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("select"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t cmd-alt-left"));
    let left = focused(&window, &mut cx);
    let before = rect_of(&window, left, &mut cx);
    testing::type_line_at_once("clear; echo select-$((6*7))", &mut cx);
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, left, cx).starts_with("select-42")
    });

    let start = text_point(1., 0.);
    let end = point(grid_point(14., 0., &mut cx).x, start.y);
    drag(start, end, Modifiers::default(), &mut cx);
    assert_eq!(rect_of(&window, left, &mut cx), before);
    let selected = selection(&window, left, &mut cx).unwrap_or_default();
    assert!(selected.starts_with("select-42"), "selected {selected:?}");
}

/// Prints the numbers 1 to 300 on lines of their own, so the scrollback holds numbered lines
/// above the screen. The command line holds no "300", so it can't end the wait.
pub(super) fn print_numbers(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once("clear; seq 1 $((150*2))", cx);
    wait_for("seq prints its last line", cx, |cx| {
        screen_text(window, id, cx).contains("300")
    });
}

/// The numbers on the selected lines, which must be one line after another.
fn selected_numbers(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Vec<u32> {
    let selected = selection(window, id, cx).unwrap_or_default();
    let numbers: Vec<u32> = selected
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    assert!(
        numbers.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "selected {selected:?}"
    );
    numbers
}

pub(super) fn display_offset(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> usize {
    read_term(window, id, cx, |term| term.grid().display_offset())
}

/// Moves the clock by `steps` steps of the edge scroll.
fn edge_scroll_steps(steps: u32, cx: &mut VisualTestContext) {
    for _ in 0..steps {
        cx.executor().advance_clock(EDGE_SCROLL_INTERVAL);
        cx.run_until_parked();
    }
}

/// Presses the left button at `from` and moves to `to` with it held.
fn press_and_move(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    let none = Modifiers::default();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.run_until_parked();
}

#[gpui::test]
fn a_drag_held_above_the_text_scrolls_back_and_selects_lines_of_the_scrollback(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("edge-up"), cx);
    let id = focused(&window, &mut cx);
    print_numbers(&window, id, &mut cx);

    // From after the number on line 2 to half a line above the text, where each step
    // scrolls one line.
    let above = text_point(1., -1.);
    press_and_move(text_point(30., 2.), above, &mut cx);
    edge_scroll_steps(10, &mut cx);
    assert_eq!(display_offset(&window, id, &mut cx), 10);

    cx.simulate_mouse_up(above, MouseButton::Left, Modifiers::default());
    edge_scroll_steps(3, &mut cx);
    assert_eq!(display_offset(&window, id, &mut cx), 10);
    // Lines 0 to 2 of the screen and the 10 lines above it.
    assert_eq!(selected_numbers(&window, id, &mut cx).len(), 13);
}

#[gpui::test]
fn a_drag_held_below_the_text_scrolls_forward_and_extends_the_selection(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("edge-down"), cx);
    let id = focused(&window, &mut cx);
    print_numbers(&window, id, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("shift-pageup shift-pageup"));
    let scrolled = display_offset(&window, id, &mut cx);
    assert!(scrolled > 6, "scrolled back {scrolled} lines");
    let lines = read_term(&window, id, &mut cx, Dimensions::screen_lines);

    // Half a line below the text, where each step scrolls one line.
    let below = text_point(60., lines as f32);
    press_and_move(text_point(1., 2.), below, &mut cx);
    edge_scroll_steps(5, &mut cx);
    assert_eq!(display_offset(&window, id, &mut cx), scrolled - 5);

    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::default());
    // Line 2 to the last line of the screen, and the 5 lines below it.
    assert_eq!(selected_numbers(&window, id, &mut cx).len(), lines - 2 + 5);
}

#[gpui::test]
fn the_wheel_during_a_drag_extends_the_selection_without_a_move(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("drag-wheel"), cx);
    let id = focused(&window, &mut cx);
    print_numbers(&window, id, &mut cx);

    let top = text_point(1., 0.);
    press_and_move(text_point(30., 2.), top, &mut cx);
    assert_eq!(selected_numbers(&window, id, &mut cx).len(), 3);
    cx.simulate_event(gpui::ScrollEvent {
        position: top,
        delta: gpui::ScrollDelta::Lines(point(0., 3.)),
        modifiers: Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    assert_eq!(selected_numbers(&window, id, &mut cx).len(), 6);
    cx.simulate_mouse_up(top, MouseButton::Left, Modifiers::default());
}

/// Starts a program in mouse mode 1000 with the SGR encoding, which prints what it reads with
/// `cat -v`. The mode goes on after `stty`, so input after the wait skips the line editing.
/// The program runs in `sh -c`, without job control, because under load the shell's job
/// control may fail to make a new process group and print an error over the first line.
pub(super) fn start_mouse_program(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once(
        "sh -c 'clear; stty -echo -icanon; printf \"\\033[?1000h\\033[?1006h\"; exec cat -v'",
        cx,
    );
    wait_for("the program turns on mouse mode", cx, |cx| {
        read_term(window, id, cx, |term| {
            term.mode()
                .contains(alacritty_terminal::term::TermMode::SGR_MOUSE)
        })
    });
}

#[gpui::test]
fn a_click_in_a_program_with_mouse_mode_is_reported_to_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("report"), cx);
    let id = focused(&window, &mut cx);
    start_mouse_program(&window, id, &mut cx);

    // Line 2 of the text, counted from 1.
    let position = text_point(1., 1.);
    cx.simulate_click(position, Modifiers::default());
    wait_for(
        "the program prints the press and the release",
        &mut cx,
        |cx| {
            let text = screen_text(&window, id, cx);
            text.contains("^[[<0;1;2M^[[<0;1;2m")
        },
    );
    assert_eq!(selection(&window, id, &mut cx), None);
}

#[gpui::test]
fn the_wheel_in_a_program_with_mouse_mode_is_reported_to_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("wheel"), cx);
    let id = focused(&window, &mut cx);
    start_mouse_program(&window, id, &mut cx);

    let position = text_point(1., 0.);
    // A positive delta scrolls toward older lines, which is the wheel turned up.
    cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Lines(point(0., 1.)),
        modifiers: Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    wait_for("the program prints the wheel", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("^[[<64;1;1M")
    });
}

#[gpui::test]
fn shift_drag_selects_in_a_program_with_mouse_mode(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("shift"), cx);
    let id = focused(&window, &mut cx);
    start_mouse_program(&window, id, &mut cx);
    testing::type_at_once("abc", &mut cx);
    wait_for("cat prints what it reads", &mut cx, |cx| {
        screen_text(&window, id, cx).starts_with("abc")
    });

    // `clear` left "abc" on the first line.
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    drag(text_point(1., 0.), text_point(48., 0.), shift, &mut cx);
    let selected = selection(&window, id, &mut cx).unwrap_or_default();
    assert!(selected.starts_with("abc"), "selected {selected:?}");
    assert!(!screen_text(&window, id, &mut cx).contains("^[["));
}

/// The grid area of the screenshot window is 474 by 197 logical pixels from (3, 40), so a
/// cell is 19.75 wide.
mod screenshots {
    use gpui::{MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};

    use super::*;

    fn mouse_move(x: f32, button: Option<MouseButton>) -> PlatformInput {
        PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(x), px(120.)),
            pressed_button: button,
            modifiers: Modifiers::default(),
        })
    }

    #[test]
    fn no_grid_lines_show_while_an_edge_is_dragged() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-drag"));
        dispatch(&mut cx, window, NewTerminal);
        // The left terminal has no focus.
        let background = cx.update(|cx| crate::look::theme(cx).unfocused_terminal_background);
        // A cell boundary is near x = 22.75, in the left terminal's empty bottom rows.
        let lines = 15.0..35.0;
        assert!(area_is(
            &screenshot(&mut cx, window),
            lines.clone(),
            row(225.),
            background
        ));

        // The shared edge is at x = 3 + 12 * 19.75 = 240.
        send(&mut cx, window, mouse_move(240., None));
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(240.), px(120.)),
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        send(&mut cx, window, PlatformInput::MouseDown(down));
        send(&mut cx, window, mouse_move(300., Some(MouseButton::Left)));
        assert!(area_is(
            &screenshot(&mut cx, window),
            lines.clone(),
            row(225.),
            background
        ));

        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: point(px(300.), px(120.)),
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        send(&mut cx, window, PlatformInput::MouseUp(up));
        assert!(area_is(
            &screenshot(&mut cx, window),
            lines,
            row(225.),
            background
        ));
        let widths: Vec<u16> = window
            .read_with(&cx, |this, _| {
                this.arrangement()
                    .grid()
                    .terminals()
                    .map(|(_, rect)| rect.width)
                    .collect()
            })
            .unwrap();
        assert_eq!(widths, vec![15, 9]);
    }
}

/// Two terminals side by side, with the right one focused. Returns the left one.
pub(super) fn two_terminals(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let (window, mut cx) = open_without_sidebar(&testing::folder(name), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    assert_ne!(focused(&window, &mut cx), first);
    (window, cx, first)
}

#[gpui::test]
fn the_first_click_on_an_unfocused_terminal_only_focuses_it(cx: &mut TestAppContext) {
    let (window, mut cx, left) = two_terminals("first-click", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    testing::type_at_once("clear; echo first-$((6*7))", &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("enter cmd-alt-right"));
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, left, cx).starts_with("first-42")
    });
    assert_ne!(focused(&window, &mut cx), left);

    // A drag that starts in the unfocused terminal's text focuses it and selects nothing.
    let start = text_point(1., 0.);
    let end = point(start.x + px(60.), start.y);
    drag(start, end, Modifiers::default(), &mut cx);
    assert!(has_keyboard(&window, left, &mut cx));
    assert_eq!(selection(&window, left, &mut cx), None);

    // The second drag selects.
    drag(start, end, Modifiers::default(), &mut cx);
    assert!(selection(&window, left, &mut cx).is_some());
}

/// Whether the last frame drew an element with the debug selector `selector`.
fn drew(selector: String, cx: &mut VisualTestContext) -> bool {
    // GPUI keeps a debug selector for the whole test, so the name lives as long.
    cx.debug_bounds(selector.leak()).is_some()
}

#[gpui::test]
fn a_click_in_an_unfocused_terminal_draws_it_focused_with_no_further_event(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = two_terminals("click-draws-focus", cx);
    let right = focused(&window, &mut cx);
    // GPUI calls focus listeners only while the window is active.
    super::attention::activate(&window, &mut cx);
    cx.dispatch_action(crate::actions::RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("r i g h t enter"));
    assert_eq!(cx.window_title().as_deref(), Some("right"));
    write_to_shell(&window, left, b"printf '\\a'\r", &mut cx);
    wait_for("the bell gives the attention mark", &mut cx, |cx| {
        drew(format!("title-row-{}: Attention", left.0), cx)
    });

    cx.simulate_click(text_point(1., 0.), Modifiers::default());
    cx.run_until_parked();
    assert!(has_keyboard(&window, left, &mut cx));
    // The system's title comes from the window's render, so it shows whether a frame drew
    // the new focus.
    assert_eq!(cx.window_title().as_deref(), Some("sh"));
    assert!(drew(format!("terminal-{}: focused", left.0), &mut cx));
    assert!(drew(format!("terminal-{}: unfocused", right.0), &mut cx));
    assert!(drew(format!("title-text-{}: focused", left.0), &mut cx));
    // The title of a terminal without the focus is dim.
    assert!(drew(format!("title-text-{}: unfocused", right.0), &mut cx));
    assert!(drew(format!("title-row-{}: Idle", left.0), &mut cx));
}

#[gpui::test]
fn a_click_in_another_terminals_text_moves_the_sidebar_to_its_folder_while_the_polls_rest(
    cx: &mut TestAppContext,
) {
    let left_folder = testing::folder("click-sidebar-left");
    let right_folder = testing::folder("click-sidebar-right");
    let (window, mut cx) = open_without_sidebar(&left_folder, cx);
    let left = focused(&window, &mut cx);
    // GPUI calls focus listeners only while the window is active.
    super::attention::activate(&window, &mut cx);
    // Each shell prints the `A` mark and reports its folder, as shell integration does at a
    // prompt, so that the folder poll and the status poll come to rest.
    let report = r#"printf '\033]133;A\007\033]7;file://%s\007' "$PWD""#;
    testing::type_line_at_once(report, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    assert_ne!(focused(&window, &mut cx), left);
    testing::type_line_at_once(
        &format!("cd '{}' && {report}", right_folder.display()),
        &mut cx,
    );
    wait_for(
        "both polls rest with the sidebar on the right terminal's folder",
        &mut cx,
        |cx| {
            let polls_rest = window
                .read_with(cx, |this, cx| {
                    this.status_poll_rests() && this.focused_folder_poll_rests(cx)
                })
                .unwrap();
            polls_rest && sidebar_folder(&window, cx).as_ref() == Some(&right_folder)
        },
    );

    cx.simulate_click(text_point(1., 0.), Modifiers::default());
    cx.run_until_parked();
    assert!(has_keyboard(&window, left, &mut cx));
    assert_eq!(sidebar_folder(&window, &mut cx), Some(left_folder));
}

#[gpui::test]
fn the_first_click_on_an_unfocused_terminal_does_not_reach_a_program(cx: &mut TestAppContext) {
    let (window, mut cx, left) = two_terminals("first-click-report", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    start_mouse_program(&window, left, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_ne!(focused(&window, &mut cx), left);

    let position = text_point(1., 1.);
    cx.simulate_click(position, Modifiers::default());
    assert!(has_keyboard(&window, left, &mut cx));
    assert!(!screen_text(&window, left, &mut cx).contains("^[[<"));

    // Once it has the keyboard, the click is reported.
    cx.simulate_click(position, Modifiers::default());
    wait_for(
        "the program prints the press and the release",
        &mut cx,
        |cx| screen_text(&window, left, cx).contains("^[[<0;1;2M^[[<0;1;2m"),
    );
}

#[gpui::test]
fn a_first_middle_or_right_click_on_an_unfocused_terminal_does_not_reach_a_program(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = two_terminals("first-click-buttons", cx);
    // GPUI tells the window about a click's focus only while the window is active, so the
    // arrangement follows the click.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    start_mouse_program(&window, left, &mut cx);
    let position = text_point(1., 1.);
    let click = |button, cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(position, button, Modifiers::default());
        cx.simulate_mouse_up(position, button, Modifiers::default());
        cx.run_until_parked();
    };

    for button in [MouseButton::Middle, MouseButton::Right] {
        cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
        assert!(!has_keyboard(&window, left, &mut cx));
        click(button, &mut cx);
        assert!(has_keyboard(&window, left, &mut cx), "{button:?}");
        assert_eq!(focused(&window, &mut cx), left, "{button:?}");
    }

    // Once it has the keyboard, a middle click is reported, and it is the only report: the
    // program read nothing from the two first clicks before it.
    click(MouseButton::Middle, &mut cx);
    wait_for(
        "the program prints the press and the release",
        &mut cx,
        |cx| screen_text(&window, left, cx).contains("^[[<1;1;2M^[[<1;1;2m"),
    );
    let text = screen_text(&window, left, &mut cx);
    assert_eq!(text.matches("^[[<").count(), 2, "{text}");
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn a_middle_click_pastes_the_text_that_a_drag_selected_in_another_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = two_terminals("middle-click-paste", cx);
    let right = focused(&window, &mut cx);
    start_cat(&window, right, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    testing::type_line_at_once("clear; echo hello", &mut cx);
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, left, cx).starts_with("hello")
    });

    // The drag ends past the end of the line, so it selects the whole word.
    drag(
        text_point(1., 0.),
        text_point(60., 0.),
        Modifiers::default(),
        &mut cx,
    );
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    let into_right = grid_point(18., 6., &mut cx);
    cx.simulate_mouse_down(into_right, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(into_right, MouseButton::Middle, Modifiers::default());
    wait_for("cat prints the pasted text", &mut cx, |cx| {
        screen_text(&window, right, cx).contains("hello")
    });
}

/// Drags `paths` from another app over the window to `to` and drops them there. The pointer
/// first crosses the window on its way to the other app, as it does for a person. GPUI hovers
/// nothing while the last input was a key, and a drag of files doesn't change that.
fn drop_files(paths: &[&str], to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(to, None, Modifiers::default());
    let paths = ExternalPaths(paths.iter().map(std::path::PathBuf::from).collect());
    cx.simulate_event(FileDropEvent::Entered {
        position: to,
        paths,
    });
    cx.simulate_event(FileDropEvent::Pending { position: to });
    cx.simulate_event(FileDropEvent::Submit { position: to });
    cx.run_until_parked();
}

#[gpui::test]
fn dropping_files_on_a_terminal_types_their_paths_and_gives_it_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("drop-files"), cx);
    let left = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    start_cat(&window, right, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert!(has_keyboard(&window, left, &mut cx));

    let into_right = grid_point(18., 6., &mut cx);
    drop_files(&["/tmp/my notes.txt", "/tmp/b.rs"], into_right, &mut cx);
    assert!(has_keyboard(&window, right, &mut cx));
    wait_for("cat prints the dropped paths", &mut cx, |cx| {
        screen_text(&window, right, cx).contains("'/tmp/my notes.txt' /tmp/b.rs ")
    });
}

#[gpui::test]
fn dragging_a_sidebar_entry_onto_a_terminal_types_its_path_and_gives_it_the_keyboard(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("drop-entry", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let terminal = focused(&window, &mut cx);
    start_cat(&window, terminal, &mut cx);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        cx.debug_bounds("sidebar-entry-0").is_some()
    });
    let path = window
        .read_with(&cx, |this, cx| this.sidebar(cx).path_of(0))
        .unwrap()
        .unwrap();

    let from = cx.debug_bounds("sidebar-entry-0").unwrap().center();
    let title = title_bounds(terminal, &mut cx);
    let to = point(title.center().x, title.bottom() + px(LINE));
    drag(from, to, Modifiers::default(), &mut cx);
    assert!(has_keyboard(&window, terminal, &mut cx));
    let typed = format!("{} ", path.display());
    wait_for("cat prints the dragged path", &mut cx, |cx| {
        screen_text(&window, terminal, cx).contains(&typed)
    });
}

#[gpui::test]
fn a_sidebar_entry_dropped_on_a_terminal_that_is_not_focused_types_there_and_focuses_it(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("drop-entry-other", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let left = focused(&window, &mut cx);
    start_cat(&window, left, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    assert_ne!(left, right);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        cx.debug_bounds("sidebar-entry-0").is_some()
    });

    let from = cx.debug_bounds("sidebar-entry-0").unwrap().center();
    let title = title_bounds(left, &mut cx);
    let to = point(title.center().x, title.bottom() + px(LINE));
    drag(from, to, Modifiers::default(), &mut cx);
    assert_eq!(focused(&window, &mut cx), left);
    assert!(has_keyboard(&window, left, &mut cx));
    let typed = format!("{} ", repo.join("a.txt").display());
    wait_for(
        "cat in the left terminal prints the dragged path",
        &mut cx,
        |cx| screen_text(&window, left, cx).contains(&typed),
    );
    // The right shell prints the marker after any bytes that reached it before, so a path
    // dropped there would show by then. The first Enter ends a line that such a path started.
    write_to_shell(&window, right, b"\recho marker-$((6*7))\r", &mut cx);
    wait_for("the right shell prints the marker", &mut cx, |cx| {
        screen_text(&window, right, cx).contains("marker-42")
    });
    assert!(!screen_text(&window, right, &mut cx).contains(&typed));
}
