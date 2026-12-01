//! The changes to the arrangement that mouse drags make, from `docs/design.md`, section
//! "Mouse". This module is in the pure core.

use super::Arrangement;
use crate::grid::{Direction, Refusal, TerminalId};

impl Arrangement {
    /// The arrangement with one edge of a terminal moved toward the cell boundary `line`,
    /// counted in columns for a left or right edge and in rows for a top or bottom edge.
    /// `None` when the edge doesn't move.
    #[must_use]
    pub(crate) fn move_edge_to(
        &self,
        id: TerminalId,
        side: Direction,
        line: u16,
    ) -> Option<Arrangement> {
        let rect = self.grid.rect(id)?;
        let delta = i32::from(line) - i32::from(rect.edge(side));
        if delta == 0 {
            return None;
        }
        let grid = self.grid.move_edge(id, side, delta).ok().or_else(|| {
            // The grid moves an edge all the way or not at all, so a drag past the smallest
            // size goes one cell at a time and stops at the last cell that fits.
            let step = delta.signum();
            std::iter::successors(self.grid.move_edge(id, side, step).ok(), |grid| {
                grid.move_edge(id, side, step).ok()
            })
            .take(delta.unsigned_abs() as usize)
            .last()
        })?;
        Some(self.with_grid(grid))
    }

    /// The arrangement with the rectangles of two terminals in the grid exchanged.
    ///
    /// # Errors
    ///
    /// Refuses when either terminal isn't in the grid.
    pub(crate) fn swap(&self, a: TerminalId, b: TerminalId) -> Result<Arrangement, Refusal> {
        Ok(self.with_grid(self.grid.swap(a, b)?))
    }
}

#[cfg(test)]
mod tests;
