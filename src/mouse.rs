//! The mouse in a terminal's text: the press, the reports a program asked for with its mouse
//! modes, the selection and the wheel. This module is in the pure core, so the view converts
//! GPUI's events first and carries out the `Step` that each event returns.

use std::time::Duration;

use alacritty_terminal::term::TermMode;

use crate::keys::{self, Modifiers};

/// The time between two steps of the edge scroll, which scrolls while a drag that selects is
/// past the top or the bottom of the text (`docs/design.md`, Terminal features).
pub(crate) const EDGE_SCROLL_INTERVAL: Duration = Duration::from_millis(50);

/// The mouse in one terminal's text between events.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TextMouse {
    /// The button held down since a press in the text. Moves and the release belong to the
    /// terminal only while it is set, so a drag that started elsewhere passes over the text.
    press: Option<Press>,
    /// The character cell of the last report, so that motion is reported once per character cell.
    reported_character_cell: Option<(usize, usize)>,
    /// The part of a line that the wheel turned and that no step has used yet.
    wheel_remainder: f32,
}

/// What the view does after a mouse event in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    /// The bytes go to the program: a mouse report, or arrow keys from the wheel.
    Write(Vec<u8>),
    /// A left press starts, extends or clears the selection, as
    /// `character_cells::selection_press` says for its click count and Shift.
    Select {
        click_count: usize,
        shift: bool,
    },
    /// A drag extends the selection to the pointer.
    Drag,
    /// A press that selected has ended, and the view copies the selection, if there is one.
    CopySelection,
    /// The view scrolls back by this many lines, up when positive. With `drag`, a drag that
    /// selects is under way, and the selection end follows to the pointer.
    Scrollback {
        lines: i32,
        drag: bool,
    },
    /// A right-click opens the context menu at the pointer.
    OpenMenu,
    /// A middle click pastes the primary selection, which only Linux has, as a paste of the
    /// clipboard (`docs/design.md`, Terminal features).
    PastePrimary,
}

impl TextMouse {
    /// Whether a button went down in the text and hasn't come up yet.
    pub(crate) fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// Whether a left press that selects is down, so a drag moves the selection end.
    fn selects(&self) -> bool {
        self.press.is_some_and(|press| !press.reported)
    }

    /// How many lines each step of the edge scroll moves, with the pointer `y` pixels below the
    /// top of a text `text_height` pixels high: up into the scrollback when positive. One line
    /// just past the edge, and one more for each `line_height` further out, so the user sets
    /// the speed. Zero over the text, without a drag that selects, and on the alternate screen,
    /// which has no scrollback.
    pub(crate) fn edge_scroll(
        &self,
        y: f32,
        text_height: f32,
        line_height: f32,
        mode: TermMode,
    ) -> i32 {
        if !self.selects() || mode.contains(TermMode::ALT_SCREEN) {
            return 0;
        }
        let lines_past = |distance: f32| 1 + (distance / line_height).floor() as i32;
        if y < 0. {
            lines_past(-y)
        } else if y >= text_height {
            -lines_past(y - text_height)
        } else {
            0
        }
    }

    /// A button going down in `character_cell`, the `click_count`th click in a row.
    #[must_use]
    pub(crate) fn down(
        &self,
        button: Button,
        click_count: usize,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        let pressed = |reported| TextMouse {
            press: Some(Press { button, reported }),
            ..*self
        };
        match press(button, mode, modifiers.shift) {
            PressKind::Report => {
                pressed(true).report(ReportKind::Press(button), character_cell, modifiers, mode)
            }
            PressKind::Select => {
                let select = Step::Select {
                    click_count,
                    shift: modifiers.shift,
                };
                (pressed(false), select)
            }
            PressKind::OpenMenu => (*self, Step::OpenMenu),
            PressKind::PastePrimary => (*self, Step::PastePrimary),
        }
    }

    /// A move of the mouse to `character_cell` with `held` buttons down.
    #[must_use]
    pub(crate) fn moved(
        &self,
        held: Held,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        let follow = after_move(self.press, held, mode, modifiers.shift);
        self.follow(follow, character_cell, modifiers, mode)
    }

    /// A button coming up in `character_cell`.
    #[must_use]
    pub(crate) fn up(
        &self,
        button: Button,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        self.follow(
            after_release(self.press, button),
            character_cell,
            modifiers,
            mode,
        )
    }

    /// A turn of the wheel by `delta` lines over `character_cell`.
    #[must_use]
    pub(crate) fn wheel(
        &self,
        delta: f32,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        let (wheel_remainder, wheel) = wheel(self.wheel_remainder, delta, mode, modifiers.shift);
        let turned = TextMouse {
            wheel_remainder,
            ..*self
        };
        match wheel {
            Wheel::Nothing => (turned, Step::Nothing),
            Wheel::Report { kind, count } => {
                match turned.report(kind, character_cell, modifiers, mode) {
                    (reported, Step::Write(bytes)) => {
                        (reported, Step::Write(bytes.repeat(count as usize)))
                    }
                    reported => reported,
                }
            }
            Wheel::Arrows(lines) => (turned, Step::Write(keys::wheel_arrows(lines, mode))),
            Wheel::Scrollback(lines) => {
                let drag = turned.selects();
                (turned, Step::Scrollback { lines, drag })
            }
        }
    }

    /// Carries out what a move or a release does.
    fn follow(
        &self,
        follow: Follow,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        match follow {
            Follow::Nothing => (*self, Step::Nothing),
            Follow::End { release } => {
                let ended = TextMouse {
                    press: None,
                    ..*self
                };
                let (ended, step) = match release {
                    Some(button) => {
                        ended.report(ReportKind::Release(button), character_cell, modifiers, mode)
                    }
                    None => (ended, Step::CopySelection),
                };
                let ended = TextMouse {
                    reported_character_cell: None,
                    ..ended
                };
                (ended, step)
            }
            Follow::Report(kind) => self.report(kind, character_cell, modifiers, mode),
            Follow::Select => (*self, Step::Drag),
        }
    }

    /// The report of `kind` in `character_cell`. Motion within the character cell of the last
    /// report is left out.
    fn report(
        &self,
        kind: ReportKind,
        character_cell: (usize, usize),
        modifiers: Modifiers,
        mode: TermMode,
    ) -> (TextMouse, Step) {
        if repeats_character_cell(kind, character_cell, self.reported_character_cell) {
            return (*self, Step::Nothing);
        }
        let reported = TextMouse {
            reported_character_cell: Some(character_cell),
            ..*self
        };
        let report = Report {
            kind,
            column: character_cell.0,
            line: character_cell.1,
            modifiers,
        };
        (
            reported,
            encode(&report, mode).map_or(Step::Nothing, Step::Write),
        )
    }
}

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
enum ReportKind {
    Press(Button),
    Release(Button),
    /// The mouse moved to another character cell, with this button held down or none.
    Motion(Option<Button>),
    WheelUp,
    WheelDown,
}

/// One mouse event in the character cell at `column` and `line`, counted from 0 at the top left of
/// the visible text.
#[derive(Clone, Copy, Debug)]
struct Report {
    /// What happened.
    kind: ReportKind,
    /// The column of the character cell, from 0.
    column: usize,
    /// The line of the character cell, from 0.
    line: usize,
    /// The modifier keys held down.
    modifiers: Modifiers,
}

/// Whether clicks, drags and the wheel inside the text go to the program instead of selecting
/// and scrolling. Shift held down selects, as in other terminals.
fn goes_to_program(mode: TermMode, shift: bool) -> bool {
    mode.intersects(TermMode::MOUSE_MODE) && !shift
}

/// Whether a press of `button` in the text opens the context menu: a right-click, unless a
/// program in mouse mode gets it (`docs/design.md`, Mouse).
pub(crate) fn opens_menu(button: Button, mode: TermMode, shift: bool) -> bool {
    press(button, mode, shift) == PressKind::OpenMenu
}

/// A mouse button that went down in the text, and whether the press went to the program as a
/// mouse report or started a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press {
    /// The button that went down.
    button: Button,
    /// Whether the press went to the program, so its release goes there too.
    reported: bool,
}

/// What a button going down in the text does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PressKind {
    /// The press goes to a program in mouse mode, and so do the moves and the release.
    Report,
    /// A left press starts a selection.
    Select,
    OpenMenu,
    PastePrimary,
}

/// What a press of `button` in the text does. A program in mouse mode gets every button
/// while Shift is up. Otherwise the left button selects, the right one opens the context menu
/// and the middle one pastes the primary selection (`docs/design.md`, Mouse).
fn press(button: Button, mode: TermMode, shift: bool) -> PressKind {
    if goes_to_program(mode, shift) {
        return PressKind::Report;
    }
    match button {
        Button::Left => PressKind::Select,
        Button::Middle => PressKind::PastePrimary,
        Button::Right => PressKind::OpenMenu,
    }
}

/// What a move or a release of the mouse does in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Follow {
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
fn after_move(press: Option<Press>, held: Held, mode: TermMode, shift: bool) -> Follow {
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
fn after_release(press: Option<Press>, button: Button) -> Follow {
    match press {
        Some(press) if press.button == button => Follow::End {
            release: press.reported.then_some(press.button),
        },
        Some(_) | None => Follow::Nothing,
    }
}

/// Whether a report of `kind` in `character_cell` repeats the last report's character cell, so
/// a motion is reported once per character cell.
fn repeats_character_cell(
    kind: ReportKind,
    character_cell: (usize, usize),
    last: Option<(usize, usize)>,
) -> bool {
    matches!(kind, ReportKind::Motion(_)) && last == Some(character_cell)
}

/// What the wheel does with the lines it turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wheel {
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
fn wheel(remainder: f32, delta: f32, mode: TermMode, shift: bool) -> (f32, Wheel) {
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
fn encode(report: &Report, mode: TermMode) -> Option<Vec<u8>> {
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
