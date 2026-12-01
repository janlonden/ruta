//! Turns mouse events inside a terminal's text into the reports a program asked for with its
//! mouse modes. This module is in the pure core, so the view converts GPUI's events first.

use alacritty_terminal::term::TermMode;

use crate::keys::Modifiers;

/// A mouse button that a report can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What happened in a report: a button went down or up, the mouse moved, or the wheel
/// turned.
pub(crate) enum ReportKind {
    Press(Button),
    Release(Button),
    /// The mouse moved to another cell, with this button held down or none.
    Motion(Option<Button>),
    WheelUp,
    WheelDown,
}

/// One mouse event in the cell at `column` and `line`, counted from 0 at the top left of the
/// visible text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Report {
    /// What happened.
    pub(crate) kind: ReportKind,
    /// The column of the cell, from 0.
    pub(crate) column: usize,
    /// The line of the cell, from 0.
    pub(crate) line: usize,
    /// The modifier keys held down.
    pub(crate) modifiers: Modifiers,
}

/// Whether clicks, drags and the wheel inside the text go to the program instead of selecting
/// and scrolling. Shift held down selects, as in other terminals.
fn goes_to_program(mode: TermMode, shift: bool) -> bool {
    mode.intersects(TermMode::MOUSE_MODE) && !shift
}

/// A mouse button that went down in the text, and whether the press went to the program as a
/// mouse report or started a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    /// The button that went down.
    pub(crate) button: Button,
    /// Whether the press went to the program, so its release goes there too.
    pub(crate) reported: bool,
}

/// The press that a button going down in the text starts: a report to a program in mouse
/// mode, or a left press that selects. `None` when the press doesn't belong to the text.
pub(crate) fn press(button: Button, mode: TermMode, shift: bool) -> Option<Press> {
    if goes_to_program(mode, shift) {
        return Some(Press {
            button,
            reported: true,
        });
    }
    (button == Button::Left).then_some(Press {
        button,
        reported: false,
    })
}

/// What a move or a release of the mouse does in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follow {
    Nothing,
    /// The press ends, and a reported press reports the release of this button.
    End {
        release: Option<Button>,
    },
    Report(ReportKind),
    /// A drag extends the selection.
    Select,
}

/// The buttons held down during a move of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    Nothing,
    /// The left button, so the move is a drag.
    Left,
    /// Another button, without the left one.
    Other,
}

/// What a move with `held` buttons down does. A move with no button down ends a press whose
/// release went somewhere the text didn't see it.
pub(crate) fn after_move(press: Option<Press>, held: Held, mode: TermMode, shift: bool) -> Follow {
    match (press, held) {
        (Some(press), Held::Nothing) => Follow::End {
            release: press.reported.then_some(press.button),
        },
        (Some(press), Held::Left | Held::Other) if press.reported => {
            Follow::Report(ReportKind::Motion(Some(press.button)))
        }
        (Some(_), Held::Left) => Follow::Select,
        (None, Held::Nothing) if goes_to_program(mode, shift) => {
            Follow::Report(ReportKind::Motion(None))
        }
        (Some(_), Held::Other) | (None, Held::Nothing | Held::Left | Held::Other) => {
            Follow::Nothing
        }
    }
}

/// What a release of `button` does. Only the button that pressed in the text ends the press.
pub(crate) fn after_release(press: Option<Press>, button: Button) -> Follow {
    match press {
        Some(press) if press.button == button => Follow::End {
            release: press.reported.then_some(press.button),
        },
        Some(_) | None => Follow::Nothing,
    }
}

/// Whether a report of `kind` in `cell` repeats the last report's cell, so a motion is
/// reported once per cell.
pub(crate) fn repeats_cell(
    kind: ReportKind,
    cell: (usize, usize),
    last: Option<(usize, usize)>,
) -> bool {
    matches!(kind, ReportKind::Motion(_)) && last == Some(cell)
}

/// What the wheel does with the lines it turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wheel {
    Nothing,
    /// A program in mouse mode gets one report per line.
    Report {
        kind: ReportKind,
        count: u32,
    },
    /// The alternate screen has no scrollback, so the wheel sends arrow keys, as other
    /// terminals do. A pager such as `less` then scrolls. A positive number scrolls up.
    Arrows(i32),
    /// The view scrolls back by this many lines, up when positive.
    Scrollback(i32),
}

/// What a turn of the wheel by `delta` lines does, with `remainder` lines left from the
/// turns before. Returns the part of a line left for the next turn.
pub(crate) fn wheel(remainder: f32, delta: f32, mode: TermMode, shift: bool) -> (f32, Wheel) {
    let turned = remainder + delta;
    let lines = turned.trunc() as i32;
    let remainder = turned - lines as f32;
    let wheel = if lines == 0 {
        Wheel::Nothing
    } else if goes_to_program(mode, shift) {
        let kind = if lines > 0 {
            ReportKind::WheelUp
        } else {
            ReportKind::WheelDown
        };
        Wheel::Report {
            kind,
            count: lines.unsigned_abs(),
        }
    } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        Wheel::Arrows(lines)
    } else {
        Wheel::Scrollback(lines)
    };
    (remainder, wheel)
}

/// Returns the bytes that report `report` to the program, or `None` when its mouse modes
/// don't ask for this event.
pub(crate) fn encode(report: &Report, mode: TermMode) -> Option<Vec<u8>> {
    if !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    let motion = |held: bool| {
        mode.contains(TermMode::MOUSE_MOTION) || held && mode.contains(TermMode::MOUSE_DRAG)
    };
    // Codes from xterm's "Mouse Tracking": buttons 0 to 2, 3 for no button, 32 more for
    // motion, and 64 and 65 for the wheel.
    let (code, pressed) = match report.kind {
        ReportKind::Press(button) => (button_code(button), true),
        ReportKind::Release(button) => (button_code(button), false),
        ReportKind::Motion(Some(button)) if motion(true) => (32 + button_code(button), true),
        ReportKind::Motion(None) if motion(false) => (32 + 3, true),
        ReportKind::Motion(_) => return None,
        ReportKind::WheelUp => (64, true),
        ReportKind::WheelDown => (65, true),
    };
    let modifiers = report.modifiers;
    let modifier_code = if modifiers.shift { 4 } else { 0 }
        + if modifiers.alt { 8 } else { 0 }
        + if modifiers.control { 16 } else { 0 };
    let (column, line) = (report.column + 1, report.line + 1);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if pressed { 'M' } else { 'm' };
        let code = code + modifier_code;
        return Some(format!("\x1b[<{code};{column};{line}{end}").into_bytes());
    }
    // The older encodings can't say which button went up.
    let code = if pressed { code } else { 3 } + modifier_code;
    let utf8 = mode.contains(TermMode::UTF8_MOUSE);
    let column = coordinate_bytes(column, utf8)?;
    let line = coordinate_bytes(line, utf8)?;
    let start = [0x1b, b'[', b'M', 32 + code];
    Some(start.into_iter().chain(column).chain(line).collect())
}

fn button_code(button: Button) -> u8 {
    match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
    }
}

/// The bytes of a coordinate counted from 1, offset by 32 as one byte, or with `utf8` as one
/// UTF-8 character. Returns `None` when the coordinate doesn't fit.
fn coordinate_bytes(coordinate: usize, utf8: bool) -> Option<Vec<u8>> {
    let value = 32 + coordinate;
    if !utf8 {
        return Some(vec![u8::try_from(value).ok()?]);
    }
    let character = char::from_u32(u32::try_from(value).ok()?)?;
    if character.len_utf8() > 2 {
        return None;
    }
    let mut buffer = [0; 2];
    Some(character.encode_utf8(&mut buffer).as_bytes().to_vec())
}

#[cfg(test)]
mod tests;
