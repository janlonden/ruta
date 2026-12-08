//! Tests of the mouse in a terminal's text: the reports a program in a mouse mode gets, the
//! press and the drag that select, and the wheel.

use super::*;

fn report(kind: ReportKind, column: usize, line: usize) -> Report {
    Report {
        kind,
        column,
        line,
        modifiers: Modifiers::default(),
    }
}

const SGR: TermMode = TermMode::MOUSE_REPORT_CLICK.union(TermMode::SGR_MOUSE);

#[test]
fn the_program_gets_the_mouse_while_it_has_a_mouse_mode_and_shift_is_up() {
    assert!(goes_to_program(TermMode::MOUSE_REPORT_CLICK, false));
    assert!(goes_to_program(TermMode::MOUSE_DRAG, false));
    assert!(goes_to_program(TermMode::MOUSE_MOTION, false));
    assert!(!goes_to_program(TermMode::MOUSE_REPORT_CLICK, true));
    assert!(!goes_to_program(TermMode::SGR_MOUSE, false));
}

#[test]
fn an_sgr_press_reports_the_button_and_the_character_cell_counted_from_1() {
    let bytes = encode(&report(ReportKind::Press(Button::Left), 4, 2), SGR);
    assert_eq!(bytes.as_deref(), Some(&b"\x1b[<0;5;3M"[..]));
}

#[test]
fn nothing_is_reported_while_the_program_has_no_mouse_mode() {
    let press = report(ReportKind::Press(Button::Left), 4, 2);
    assert_eq!(encode(&press, TermMode::SGR_MOUSE), None);
    assert_eq!(encode(&press, TermMode::empty()), None);
}

#[test]
fn an_sgr_release_ends_with_a_lowercase_m_and_keeps_the_button() {
    let bytes = encode(&report(ReportKind::Release(Button::Right), 0, 0), SGR);
    assert_eq!(bytes.as_deref(), Some(&b"\x1b[<2;1;1m"[..]));
}

#[test]
fn without_sgr_a_press_is_three_bytes_offset_by_32() {
    let bytes = encode(
        &report(ReportKind::Press(Button::Middle), 4, 2),
        TermMode::MOUSE_REPORT_CLICK,
    );
    assert_eq!(bytes, Some(vec![0x1b, b'[', b'M', 32 + 1, 32 + 5, 32 + 3]));
}

#[test]
fn without_sgr_a_release_does_not_say_which_button() {
    let bytes = encode(
        &report(ReportKind::Release(Button::Right), 0, 0),
        TermMode::MOUSE_REPORT_CLICK,
    );
    assert_eq!(bytes, Some(vec![0x1b, b'[', b'M', 32 + 3, 33, 33]));
}

#[test]
fn shift_alt_and_control_add_4_8_and_16_to_the_button() {
    let mut press = report(ReportKind::Press(Button::Left), 0, 0);
    press.modifiers = Modifiers {
        shift: true,
        alt: true,
        control: true,
        platform: false,
    };
    let bytes = encode(&press, SGR);
    assert_eq!(bytes.as_deref(), Some(&b"\x1b[<28;1;1M"[..]));
}

#[test]
fn motion_with_a_button_held_is_reported_from_mode_1002_and_adds_32() {
    let drag = report(ReportKind::Motion(Some(Button::Left)), 1, 1);
    assert_eq!(encode(&drag, SGR), None);
    let mode = TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE;
    assert_eq!(encode(&drag, mode).as_deref(), Some(&b"\x1b[<32;2;2M"[..]));
    let mode = TermMode::MOUSE_MOTION | TermMode::SGR_MOUSE;
    assert_eq!(encode(&drag, mode).as_deref(), Some(&b"\x1b[<32;2;2M"[..]));
}

#[test]
fn motion_without_a_button_is_reported_only_from_mode_1003() {
    let motion = report(ReportKind::Motion(None), 1, 1);
    let mode = TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE;
    assert_eq!(encode(&motion, mode), None);
    let mode = TermMode::MOUSE_MOTION | TermMode::SGR_MOUSE;
    assert_eq!(
        encode(&motion, mode).as_deref(),
        Some(&b"\x1b[<35;2;2M"[..])
    );
}

#[test]
fn the_wheel_is_button_64_up_and_65_down() {
    let up = encode(&report(ReportKind::WheelUp, 0, 0), SGR);
    assert_eq!(up.as_deref(), Some(&b"\x1b[<64;1;1M"[..]));
    let down = encode(
        &report(ReportKind::WheelDown, 0, 0),
        TermMode::MOUSE_REPORT_CLICK,
    );
    assert_eq!(down, Some(vec![0x1b, b'[', b'M', 32 + 65, 33, 33]));
}

#[test]
fn without_sgr_a_character_cell_past_column_or_line_222_is_not_reported() {
    let far = report(ReportKind::Press(Button::Left), 223, 0);
    assert_eq!(encode(&far, TermMode::MOUSE_REPORT_CLICK), None);
    let last = report(ReportKind::Press(Button::Left), 222, 0);
    let bytes = encode(&last, TermMode::MOUSE_REPORT_CLICK).unwrap();
    assert_eq!(bytes[4], 255);
}

#[test]
fn utf8_mode_writes_a_coordinate_from_95_on_as_two_bytes() {
    let mode = TermMode::MOUSE_REPORT_CLICK | TermMode::UTF8_MOUSE;
    let bytes = encode(&report(ReportKind::Press(Button::Left), 300, 2), mode);
    // 32 + 1 + 300 = 333 is U+014D, which UTF-8 writes as C5 8D.
    assert_eq!(bytes, Some(vec![0x1b, b'[', b'M', 32, 0xC5, 0x8D, 32 + 3]));
}

const LEFT: Press = Press {
    button: Button::Left,
    reported: false,
};

const REPORTED: Press = Press {
    button: Button::Left,
    reported: true,
};

#[test]
fn a_press_goes_to_a_program_in_mouse_mode_and_otherwise_a_left_press_selects() {
    let step = |button, modifiers, mode| {
        TextMouse::default()
            .down(button, 1, (0, 0), modifiers, mode)
            .1
    };
    let select = |shift| Step::Select {
        click_count: 1,
        shift,
    };
    assert!(matches!(step(Button::Right, NO_KEYS, SGR), Step::Write(_)));
    assert_eq!(step(Button::Left, SHIFT, SGR), select(true));
    assert_eq!(
        step(Button::Left, NO_KEYS, TermMode::empty()),
        select(false)
    );
    assert_eq!(
        step(Button::Right, NO_KEYS, TermMode::empty()),
        Step::OpenMenu
    );
}

#[test]
fn a_move_with_a_reported_press_reports_motion_with_its_button() {
    let follow = after_move(Some(REPORTED), Held::Left, SGR, false);
    assert_eq!(
        follow,
        Follow::Report(ReportKind::Motion(Some(Button::Left)))
    );
}

#[test]
fn a_drag_with_a_selecting_press_selects() {
    assert_eq!(
        after_move(Some(LEFT), Held::Left, TermMode::empty(), false),
        Follow::Select
    );
    assert_eq!(
        after_move(Some(LEFT), Held::Other, TermMode::empty(), false),
        Follow::Nothing
    );
}

#[test]
fn a_move_without_a_press_reports_motion_only_to_a_program_in_mouse_mode() {
    assert_eq!(
        after_move(None, Held::Nothing, SGR, false),
        Follow::Report(ReportKind::Motion(None))
    );
    assert_eq!(after_move(None, Held::Nothing, SGR, true), Follow::Nothing);
    assert_eq!(after_move(None, Held::Left, SGR, false), Follow::Nothing);
}

#[test]
fn a_release_of_the_pressed_button_ends_the_press() {
    assert_eq!(
        after_release(Some(REPORTED), Button::Left),
        Follow::End {
            release: Some(Button::Left)
        }
    );
    assert_eq!(
        after_release(Some(LEFT), Button::Left),
        Follow::End { release: None }
    );
    assert_eq!(after_release(Some(LEFT), Button::Right), Follow::Nothing);
    assert_eq!(after_release(None, Button::Left), Follow::Nothing);
}

#[test]
fn motion_within_the_character_cell_of_the_last_report_is_left_out() {
    let motion = ReportKind::Motion(None);
    assert!(repeats_character_cell(motion, (3, 4), Some((3, 4))));
    assert!(!repeats_character_cell(motion, (3, 5), Some((3, 4))));
    assert!(!repeats_character_cell(
        ReportKind::Press(Button::Left),
        (3, 4),
        Some((3, 4))
    ));
}

#[test]
fn the_wheel_on_the_alternate_screen_sends_arrow_keys() {
    let alternate = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
    assert_eq!(wheel(0., -2., alternate, false).1, Wheel::Arrows(-2));
    assert_eq!(
        wheel(0., -2., TermMode::ALT_SCREEN, false).1,
        Wheel::Scrollback(-2)
    );
}

const DRAG: TermMode = SGR.union(TermMode::MOUSE_DRAG);
const NO_KEYS: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NO_KEYS
};

fn written(step: &Step) -> &[u8] {
    match step {
        Step::Write(bytes) => bytes,
        other => panic!("expected bytes, got {other:?}"),
    }
}

#[test]
fn a_drag_in_a_program_with_mouse_mode_reports_the_press_each_new_character_cell_and_the_release() {
    let (mouse, step) = TextMouse::default().down(Button::Left, 1, (4, 2), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<0;5;3M");
    assert!(mouse.is_pressed());
    let (mouse, step) = mouse.moved(Held::Left, (4, 2), NO_KEYS, DRAG);
    assert_eq!(step, Step::Nothing);
    let (mouse, step) = mouse.moved(Held::Left, (5, 2), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<32;6;3M");
    let (mouse, step) = mouse.moved(Held::Left, (5, 2), NO_KEYS, DRAG);
    assert_eq!(step, Step::Nothing);
    let (mouse, step) = mouse.up(Button::Left, (5, 2), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<0;6;3m");
    assert!(!mouse.is_pressed());
}

#[test]
fn a_new_press_in_the_character_cell_of_the_last_release_is_reported_again() {
    let (mouse, _) = TextMouse::default().down(Button::Left, 1, (1, 1), NO_KEYS, DRAG);
    let (mouse, _) = mouse.up(Button::Left, (1, 1), NO_KEYS, DRAG);
    let (_, step) = mouse.down(Button::Left, 1, (1, 1), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<0;2;2M");
}

#[test]
fn a_left_press_outside_a_mouse_mode_selects_and_a_drag_extends_the_selection() {
    let (mouse, step) =
        TextMouse::default().down(Button::Left, 2, (0, 0), NO_KEYS, TermMode::empty());
    assert_eq!(
        step,
        Step::Select {
            click_count: 2,
            shift: false
        }
    );
    let (mouse, step) = mouse.moved(Held::Left, (3, 0), NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::Drag);
    let (mouse, step) = mouse.up(Button::Left, (3, 0), NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::CopySelection);
    assert!(!mouse.is_pressed());
}

#[test]
fn a_right_press_opens_the_menu_unless_a_program_in_mouse_mode_gets_it() {
    let opens =
        |modifiers, mode| TextMouse::default().down(Button::Right, 1, (0, 0), modifiers, mode);
    let (mouse, step) = opens(NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::OpenMenu);
    assert!(!mouse.is_pressed());
    let (mouse, step) = opens(SHIFT, SGR);
    assert_eq!(step, Step::OpenMenu);
    assert!(!mouse.is_pressed());
    let (mouse, step) = opens(NO_KEYS, SGR);
    assert_eq!(written(&step), b"\x1b[<2;1;1M");
    assert!(mouse.is_pressed());
    assert!(opens_menu(Button::Right, TermMode::empty(), false));
    assert!(!opens_menu(Button::Right, SGR, false));
    assert!(!opens_menu(Button::Left, TermMode::empty(), false));
}

#[test]
fn a_middle_press_pastes_the_primary_selection_unless_a_program_in_mouse_mode_gets_it() {
    let pastes =
        |modifiers, mode| TextMouse::default().down(Button::Middle, 1, (0, 0), modifiers, mode);
    let (mouse, step) = pastes(NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::PastePrimary);
    assert!(!mouse.is_pressed());
    let (mouse, step) = pastes(SHIFT, SGR);
    assert_eq!(step, Step::PastePrimary);
    assert!(!mouse.is_pressed());
    let (mouse, step) = pastes(NO_KEYS, SGR);
    assert_eq!(written(&step), b"\x1b[<1;1;1M");
    assert!(mouse.is_pressed());
}

#[test]
fn a_press_with_shift_selects_and_copies_also_in_a_program_with_mouse_mode() {
    let (mouse, _) = TextMouse::default().down(Button::Left, 1, (0, 0), SHIFT, SGR);
    let (_, step) = mouse.up(Button::Left, (3, 0), SHIFT, SGR);
    assert_eq!(step, Step::CopySelection);
    // A release of another button leaves the press as it was.
    let (mouse, _) = TextMouse::default().down(Button::Left, 1, (0, 0), NO_KEYS, TermMode::empty());
    let (_, step) = mouse.up(Button::Right, (3, 0), NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::Nothing);
}

#[test]
fn a_move_with_no_button_held_ends_a_press_whose_release_went_elsewhere() {
    let (mouse, _) = TextMouse::default().down(Button::Left, 1, (1, 1), NO_KEYS, DRAG);
    let (mouse, step) = mouse.moved(Held::Nothing, (9, 9), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<0;10;10m");
    assert!(!mouse.is_pressed());

    // A press that selected has no release to report, also when the program has asked for
    // the mouse since. It copies its selection.
    let (mouse, _) = TextMouse::default().down(Button::Left, 1, (1, 1), NO_KEYS, TermMode::empty());
    let (mouse, step) = mouse.moved(Held::Nothing, (9, 9), NO_KEYS, SGR);
    assert_eq!(step, Step::CopySelection);
    assert!(!mouse.is_pressed());
}

#[test]
fn the_wheel_keeps_the_part_of_a_line_it_has_not_turned_yet() {
    let turn =
        |mouse: TextMouse, delta: f32| mouse.wheel(delta, (0, 0), NO_KEYS, TermMode::empty());
    let (mouse, step) = turn(TextMouse::default(), 0.25);
    assert_eq!(step, Step::Nothing);
    let (mouse, step) = turn(mouse, 0.5);
    assert_eq!(step, Step::Nothing);
    assert!((mouse.wheel_remainder - 0.75).abs() < f32::EPSILON);
    let (mouse, step) = turn(mouse, 1.5);
    assert_eq!(
        step,
        Step::Scrollback {
            lines: 2,
            drag: false
        }
    );
    assert!((mouse.wheel_remainder - 0.25).abs() < f32::EPSILON);
}

#[test]
fn the_wheel_goes_to_a_program_in_mouse_mode_once_per_line() {
    let (_, step) = TextMouse::default().wheel(3., (0, 0), NO_KEYS, SGR);
    assert_eq!(written(&step), b"\x1b[<64;1;1M".repeat(3));
    let (_, step) = TextMouse::default().wheel(-2., (0, 0), NO_KEYS, SGR);
    assert_eq!(written(&step), b"\x1b[<65;1;1M".repeat(2));
    let shift = Modifiers {
        shift: true,
        ..NO_KEYS
    };
    let (_, step) = TextMouse::default().wheel(3., (0, 0), shift, SGR);
    assert_eq!(
        step,
        Step::Scrollback {
            lines: 3,
            drag: false
        }
    );
}

/// A press that selects in a terminal on `mode`'s screen.
fn selecting(mode: TermMode) -> TextMouse {
    TextMouse::default()
        .down(Button::Left, 1, (1, 1), NO_KEYS, mode)
        .0
}

/// A text of 10 lines of 18 pixels.
const TEXT_HEIGHT: f32 = 180.;
const LINE_HEIGHT: f32 = 18.;

#[test]
fn a_drag_that_selects_scrolls_past_the_edge_faster_the_further_out_it_is() {
    let mouse = selecting(TermMode::empty());
    let lines = |y: f32| mouse.edge_scroll(y, TEXT_HEIGHT, LINE_HEIGHT, TermMode::empty());
    assert_eq!(lines(0.), 0);
    assert_eq!(lines(179.), 0);
    // Above the text it scrolls back, and below it forward.
    assert_eq!(lines(-1.), 1);
    assert_eq!(lines(-18.), 2);
    assert_eq!(lines(-40.), 3);
    assert_eq!(lines(180.), -1);
    assert_eq!(lines(200.), -2);
}

#[test]
fn nothing_scrolls_past_the_edge_without_a_drag_that_selects_in_the_scrollback() {
    let above = -20.;
    let none = TextMouse::default();
    assert_eq!(
        none.edge_scroll(above, TEXT_HEIGHT, LINE_HEIGHT, TermMode::empty()),
        0
    );
    // A program in mouse mode gets the drag.
    let reported = selecting(SGR);
    assert_eq!(
        reported.edge_scroll(above, TEXT_HEIGHT, LINE_HEIGHT, SGR),
        0
    );
    // The alternate screen has no scrollback.
    let alternate = selecting(TermMode::ALT_SCREEN);
    assert_eq!(
        alternate.edge_scroll(above, TEXT_HEIGHT, LINE_HEIGHT, TermMode::ALT_SCREEN),
        0
    );
}

#[test]
fn the_wheel_during_a_drag_that_selects_moves_the_selection_end_too() {
    let (_, step) = selecting(TermMode::empty()).wheel(2., (0, 0), NO_KEYS, TermMode::empty());
    assert_eq!(
        step,
        Step::Scrollback {
            lines: 2,
            drag: true
        }
    );
}
