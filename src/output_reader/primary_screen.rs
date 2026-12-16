//! The primary screen of a terminal while a program such as vim shows the alternate screen.
//! alacritty's `Term` gives access to the shown screen only. This module is in the pure core.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Grid;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

/// Runs `run` on `term` while its primary screen is the shown one, with the alternate screen that
/// a program shows, and returns its result. `term` must show the alternate screen, and shows it
/// again after.
// `swap_alt` is the only way to the primary screen, so the terminal changes in place. The swap
// back clears the alternate screen and the selection, so copies of them go back.
pub(crate) fn with_primary_screen<L: EventListener, R>(
    term: &mut Term<L>,
    run: impl FnOnce(&mut Term<L>, &Grid<Cell>) -> R,
) -> R {
    let flags = *term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL;
    let alternate = term.grid().clone();
    let selection = term.selection.take();
    term.swap_alt();
    let returned = run(term, &alternate);
    term.swap_alt();
    *term.grid_mut() = alternate;
    term.selection = selection;
    // The swaps set the Kitty keyboard flags from the top of their stack, which a program
    // may have replaced without a push.
    if *term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL != flags {
        let replace = format!("\x1b[={};1u", keyboard_flags(flags));
        Processor::<StdSyncHandler>::new().advance(term, replace.as_bytes());
    }
    returned
}

/// The Kitty keyboard flags of `mode` as the protocol numbers them.
#[must_use]
pub(crate) fn keyboard_flags(mode: TermMode) -> u32 {
    (mode & TermMode::KITTY_KEYBOARD_PROTOCOL).bits()
        >> TermMode::DISAMBIGUATE_ESC_CODES.bits().trailing_zeros()
}
