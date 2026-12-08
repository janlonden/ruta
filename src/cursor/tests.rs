//! Tests of the cursor that a terminal shows, from the bytes a program prints and the config
//! file's setting.

use alacritty_terminal::Term;
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::*;
use crate::config::SCROLLBACK_LINES;
use crate::pty::term_config;
use crate::terminal_size::Size;

const BLINKING_BAR: Cursor = Cursor {
    shape: Shape::Bar,
    blink: true,
};

/// A terminal state after a program prints `bytes`.
fn term_after(bytes: &str) -> Term<VoidListener> {
    let size = Size {
        columns: 80,
        lines: 24,
        cell_width: 8,
        cell_height: 16,
    };
    let mut term = Term::new(term_config(SCROLLBACK_LINES), &size, VoidListener);
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    processor.advance(&mut term, bytes.as_bytes());
    term
}

/// The cursor that shows after a program prints `bytes`, with the config file's `setting`.
fn shown_after(bytes: &str, setting: Cursor) -> CursorStyle {
    shown(term_after(bytes).cursor_style(), setting)
}

#[test]
fn the_config_files_cursor_shows_until_a_program_sets_one_and_again_after_its_reset() {
    let blinking_beam = CursorStyle {
        shape: CursorShape::Beam,
        blinking: true,
    };
    assert_eq!(shown_after("", BLINKING_BAR), blinking_beam);
    assert_eq!(
        shown_after("\x1b[4 q", BLINKING_BAR),
        CursorStyle {
            shape: CursorShape::Underline,
            blinking: false,
        }
    );
    assert_eq!(shown_after("\x1b[4 q\x1b[0 q", BLINKING_BAR), blinking_beam);
}

#[test]
fn the_blink_mode_that_xterms_cnorm_turns_off_keeps_the_config_files_cursor() {
    // `cnorm`, which less and vim print as they show the cursor again.
    assert_eq!(
        shown_after("\x1b[?12l\x1b[?25h", BLINKING_BAR),
        CursorStyle {
            shape: CursorShape::Beam,
            blinking: true,
        }
    );
}

#[test]
fn only_the_terminal_with_the_keyboard_blinks() {
    assert!(blinks(true, UNSET, BLINKING_BAR));
    assert!(!blinks(false, UNSET, BLINKING_BAR));
    assert!(!blinks(true, UNSET, Cursor::default()));
}

#[test]
fn a_cursor_that_the_program_hides_stays_hidden_whatever_its_shape() {
    let renderable = |bytes: &str| {
        let term = term_after(bytes);
        let shape = term.renderable_content().cursor.shape;
        drawn_shape(shape, term.cursor_style(), BLINKING_BAR)
    };
    assert_eq!(renderable("\x1b[?25l"), CursorShape::Hidden);
    assert_eq!(renderable("\x1b[4 q\x1b[?25l"), CursorShape::Hidden);
    assert_eq!(renderable(""), CursorShape::Beam);
}
