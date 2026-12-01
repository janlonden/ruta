//! Tests of the mouse reports a program in a mouse mode gets.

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
fn an_sgr_press_reports_the_button_and_the_cell_counted_from_1() {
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
fn without_sgr_a_cell_past_column_or_line_222_is_not_reported() {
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
    assert_eq!(
        press(Button::Right, SGR, false),
        Some(Press {
            button: Button::Right,
            reported: true
        })
    );
    assert_eq!(press(Button::Left, SGR, true), Some(LEFT));
    assert_eq!(press(Button::Left, TermMode::empty(), false), Some(LEFT));
    assert_eq!(press(Button::Right, TermMode::empty(), false), None);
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
fn a_move_with_no_button_held_ends_a_press_whose_release_went_elsewhere() {
    let follow = after_move(Some(REPORTED), Held::Nothing, SGR, false);
    assert_eq!(
        follow,
        Follow::End {
            release: Some(Button::Left)
        }
    );
    let follow = after_move(Some(LEFT), Held::Nothing, SGR, false);
    assert_eq!(follow, Follow::End { release: None });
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
fn motion_within_the_cell_of_the_last_report_is_left_out() {
    let motion = ReportKind::Motion(None);
    assert!(repeats_cell(motion, (3, 4), Some((3, 4))));
    assert!(!repeats_cell(motion, (3, 5), Some((3, 4))));
    assert!(!repeats_cell(
        ReportKind::Press(Button::Left),
        (3, 4),
        Some((3, 4))
    ));
}

#[test]
fn the_wheel_keeps_the_part_of_a_line_it_has_not_turned_yet() {
    let (remainder, turned) = wheel(0.25, 0.5, TermMode::empty(), false);
    assert_eq!(turned, Wheel::Nothing);
    assert!((remainder - 0.75).abs() < f32::EPSILON);
    let (remainder, turned) = wheel(0.75, 1.5, TermMode::empty(), false);
    assert_eq!(turned, Wheel::Scrollback(2));
    assert!((remainder - 0.25).abs() < f32::EPSILON);
}

#[test]
fn the_wheel_goes_to_a_program_in_mouse_mode_once_per_line() {
    assert_eq!(
        wheel(0., 3., SGR, false).1,
        Wheel::Report {
            kind: ReportKind::WheelUp,
            count: 3
        }
    );
    assert_eq!(
        wheel(0., -2., SGR, false).1,
        Wheel::Report {
            kind: ReportKind::WheelDown,
            count: 2
        }
    );
    assert_eq!(wheel(0., 3., SGR, true).1, Wheel::Scrollback(3));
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

fn written(step: &Step) -> &[u8] {
    match step {
        Step::Write(bytes) => bytes,
        other => panic!("expected bytes, got {other:?}"),
    }
}

#[test]
fn a_drag_in_a_program_with_mouse_mode_reports_the_press_each_new_cell_and_the_release() {
    let (mouse, step) = TextMouse::default()
        .down(Button::Left, 1, (4, 2), NO_KEYS, DRAG)
        .unwrap();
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
fn a_new_press_in_the_cell_of_the_last_release_is_reported_again() {
    let (mouse, _) = TextMouse::default()
        .down(Button::Left, 1, (1, 1), NO_KEYS, DRAG)
        .unwrap();
    let (mouse, _) = mouse.up(Button::Left, (1, 1), NO_KEYS, DRAG);
    let (_, step) = mouse.down(Button::Left, 1, (1, 1), NO_KEYS, DRAG).unwrap();
    assert_eq!(written(&step), b"\x1b[<0;2;2M");
}

#[test]
fn a_left_press_outside_a_mouse_mode_selects_and_a_drag_extends_the_selection() {
    let (mouse, step) = TextMouse::default()
        .down(Button::Left, 2, (0, 0), NO_KEYS, TermMode::empty())
        .unwrap();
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
    assert_eq!(step, Step::Nothing);
    assert!(!mouse.is_pressed());
    assert_eq!(
        TextMouse::default().down(Button::Right, 1, (0, 0), NO_KEYS, TermMode::empty()),
        None
    );
}

#[test]
fn a_move_with_no_button_ends_a_press_whose_release_went_elsewhere() {
    let (mouse, _) = TextMouse::default()
        .down(Button::Left, 1, (1, 1), NO_KEYS, DRAG)
        .unwrap();
    let (mouse, step) = mouse.moved(Held::Nothing, (9, 9), NO_KEYS, DRAG);
    assert_eq!(written(&step), b"\x1b[<0;10;10m");
    assert!(!mouse.is_pressed());
}

#[test]
fn the_wheel_keeps_the_part_of_a_line_for_the_next_turn() {
    let (mouse, step) = TextMouse::default().wheel(0.6, (0, 0), NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::Nothing);
    let (_, step) = mouse.wheel(0.6, (0, 0), NO_KEYS, TermMode::empty());
    assert_eq!(step, Step::Scrollback(1));
}

#[test]
fn the_wheel_in_a_program_with_mouse_mode_sends_one_report_per_line() {
    let (_, step) = TextMouse::default().wheel(2., (0, 0), NO_KEYS, SGR);
    assert_eq!(written(&step), b"\x1b[<64;1;1M\x1b[<64;1;1M");
}
