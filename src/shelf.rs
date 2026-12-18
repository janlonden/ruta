//! The layout of the Shelf from `docs/design.md`, section "Minimized terminals": how many
//! entries show, and the "+N" entry that counts the rest. This module is in the pure core.

use crate::status::{Ending, Mark, MinimizedTerminal};

/// How many entries of `entries`, the widths of the Shelf's entries in its order, show from
/// the start in `room`, with `gap` between two entries. When they don't all fit, as many show
/// as fit beside the "+N" entry of width `more`, which may be none.
#[must_use]
pub(crate) fn shown_entries(entries: &[f32], more: f32, gap: f32, room: f32) -> usize {
    let row = |widths: &[f32], more: Option<f32>| {
        let (count, sum) = widths
            .iter()
            .copied()
            .chain(more)
            .fold((0_usize, 0.), |(count, sum), width| {
                (count + 1, sum + width)
            });
        sum + gap * count.saturating_sub(1) as f32
    };
    if row(entries, None) <= room {
        return entries.len();
    }
    (0..entries.len())
        .rev()
        .find(|&shown| row(&entries[..shown], Some(more)) <= room)
        .unwrap_or(0)
}

/// The "+N" entry at the end of the Shelf: how many minimized terminals the Shelf leaves out,
/// and the most urgent of their marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct More {
    /// How many minimized terminals the Shelf leaves out.
    pub(crate) count: usize,
    /// The most urgent mark among them.
    pub(crate) mark: Mark,
}

/// The text of the "+N" entry for `count` minimized terminals.
pub(crate) fn more_label(count: usize) -> String {
    format!("+{count}")
}

/// The "+N" entry for the minimized terminals the Shelf leaves out, or `None` when it shows
/// them all.
#[must_use]
pub(crate) fn more(hidden: &[MinimizedTerminal]) -> Option<More> {
    let mark = hidden
        .iter()
        .map(|terminal| terminal.mark)
        .max_by_key(|&mark| urgency(mark))?;
    Some(More {
        count: hidden.len(),
        mark,
    })
}

/// How much a mark asks for the user, which picks the mark of the "+N" entry.
fn urgency(mark: Mark) -> u8 {
    match mark {
        Mark::Idle => 0,
        Mark::Running => 1,
        Mark::Ended(Ending::Finished) => 2,
        Mark::Ended(Ending::Failed) => 3,
        Mark::Attention => 4,
    }
}

#[cfg(test)]
mod tests;
