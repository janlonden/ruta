//! The terminals of one window on the grid, the minimized ones, and which one has the focus.
//! This module is in the pure core and knows nothing about processes. The commands of
//! `docs/design.md`, section "Keyboard", that change the grid work on this type.

use crate::grid::{Direction, Grid, GridSize, Rect, Refusal, Split, TerminalId};

/// The grid of a window, its minimized terminals and its focused terminal. Each change
/// returns a new arrangement and leaves the old one as it was, so a refused change needs no
/// undo.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Arrangement {
    grid: Grid,
    focused: Option<TerminalId>,
    next_id: u64,
    /// The minimized terminals in the order of the minimized bar, each with the rectangle
    /// it covered.
    minimized: Vec<(TerminalId, Rect)>,
    /// Whether the focused terminal covers the whole grid while the others keep their
    /// rectangles.
    zoomed: bool,
}

impl Arrangement {
    /// An arrangement with no terminals on a grid of `size`.
    pub(crate) fn new(size: GridSize) -> Arrangement {
        Arrangement {
            grid: Grid::new(size),
            focused: None,
            next_id: 1,
            minimized: Vec::new(),
            zoomed: false,
        }
    }

    /// An arrangement with terminals already placed, such as a saved one.
    ///
    /// # Errors
    ///
    /// Refuses the terminals as `Grid::with_terminals` does.
    pub(crate) fn with_terminals(
        size: GridSize,
        terminals: impl IntoIterator<Item = (TerminalId, Rect)>,
        focused: Option<TerminalId>,
    ) -> Result<Arrangement, Refusal> {
        let grid = Grid::with_terminals(size, terminals)?;
        let next_id = grid.terminals().map(|(id, _)| id.0 + 1).max().unwrap_or(1);
        let focused = focused
            .filter(|id| grid.rect(*id).is_some())
            .or_else(|| grid.terminals().next().map(|(id, _)| id));
        Ok(Arrangement {
            grid,
            focused,
            next_id,
            minimized: Vec::new(),
            zoomed: false,
        })
    }

    /// Adds minimized terminals to the end of the minimized bar, each with the rectangle it
    /// covered, such as those of a saved arrangement.
    #[must_use]
    pub(crate) fn with_minimized(
        self,
        terminals: impl IntoIterator<Item = (TerminalId, Rect)>,
    ) -> Self {
        let minimized: Vec<(TerminalId, Rect)> =
            self.minimized.into_iter().chain(terminals).collect();
        let next_id = minimized
            .iter()
            .map(|(id, _)| id.0 + 1)
            .fold(self.next_id, u64::max);
        Arrangement {
            next_id,
            minimized,
            ..self
        }
    }

    /// The grid with the rectangles of the terminals on it.
    pub(crate) fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The focused terminal, or `None` while the grid is empty.
    pub(crate) fn focused(&self) -> Option<TerminalId> {
        self.focused
    }

    /// The zoomed terminal, which is always the focused terminal, or `None` when no terminal
    /// is zoomed.
    pub(crate) fn zoomed(&self) -> Option<TerminalId> {
        self.focused.filter(|_| self.zoomed)
    }

    /// The terminals the window draws, each with the rectangle it draws it on: only the
    /// zoomed terminal over the whole grid, or every terminal on its own rectangle. The window
    /// asks on every frame, so this allocates nothing.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (TerminalId, Rect)> + '_ {
        let zoomed = self.zoomed().map(|id| (id, self.grid.whole()));
        self.grid
            .terminals()
            .filter(move |_| zoomed.is_none())
            .chain(zoomed)
    }

    /// Whether a drag may start, on an edge to resize or on a title to swap. While a terminal
    /// is zoomed the window draws no edge and no other terminal to swap with.
    pub(crate) fn can_drag(&self) -> bool {
        self.zoomed().is_none()
    }

    /// The arrangement with the focused terminal zoomed, or with the zoom ended when it was
    /// zoomed. No rectangle changes. Returns `None` when no terminal has the focus.
    #[must_use]
    pub(crate) fn toggle_zoom(&self) -> Option<Arrangement> {
        self.focused?;
        Some(Arrangement {
            zoomed: !self.zoomed,
            ..self.clone()
        })
    }

    /// Whether the window has no terminals, neither in the grid nor minimized.
    pub(crate) fn is_empty(&self) -> bool {
        self.grid.terminals().next().is_none() && self.minimized.is_empty()
    }

    /// The arrangement with a new terminal that splits the focused one along its longer
    /// side and has the focus, and the new terminal's id.
    ///
    /// # Errors
    ///
    /// Refuses as `split` does.
    pub(crate) fn open(&self) -> Result<(Arrangement, TerminalId), Refusal> {
        self.split(Split::LongerSide)
    }

    /// The arrangement with a new terminal that splits the focused one as `split` says and
    /// has the focus, and the new terminal's id.
    ///
    /// # Errors
    ///
    /// Refuses as `Grid::split` does.
    pub(crate) fn split(&self, split: Split) -> Result<(Arrangement, TerminalId), Refusal> {
        let id = TerminalId(self.next_id);
        let grid = self.grid.split(id, self.focused, split)?;
        let opened = Arrangement {
            focused: Some(id),
            next_id: self.next_id + 1,
            ..self.with_grid(grid)
        };
        Ok((opened, id))
    }

    /// The arrangement without a terminal of the grid or the minimized bar, and the
    /// rectangle the terminal covered.
    #[must_use]
    pub(crate) fn close(&self, id: TerminalId) -> Option<(Arrangement, Rect)> {
        if let Some(taken) = self.take_out(id) {
            return Some(taken);
        }
        let rect = self.minimized_rect(id)?;
        let closed = Arrangement {
            grid: self.grid.clone(),
            focused: self.focused,
            next_id: self.next_id,
            minimized: self.minimized_without(id),
            zoomed: false,
        };
        Some((closed, rect))
    }

    /// The arrangement after the shell of terminal `id` exited, and the rectangle the terminal
    /// covered. It closes the terminal as `close` does, except that the zoom stays when another
    /// terminal is zoomed, because only a change the user makes ends a zoom
    /// (`docs/design.md`, Grid and terminals).
    #[must_use]
    pub(crate) fn exit(&self, id: TerminalId) -> Option<(Arrangement, Rect)> {
        let (closed, rect) = self.close(id)?;
        let zoomed = self.zoomed().is_some_and(|zoomed| zoomed != id);
        Some((Arrangement { zoomed, ..closed }, rect))
    }

    /// The arrangement without a terminal of the grid, and the rectangle the terminal
    /// covered. When it had the focus, the focus moves to the terminal that grew into its top
    /// left cell.
    fn take_out(&self, id: TerminalId) -> Option<(Arrangement, Rect)> {
        let (grid, rect) = self.grid.remove(id)?;
        let taken = self.with_grid(grid);
        if self.focused != Some(id) {
            return Some((taken, rect));
        }
        let focused = taken.grid.terminal_at(rect.x, rect.y).or_else(|| {
            // Nothing grew into that cell when the closed terminal leaves a hole.
            taken.grid.terminals().next().map(|(id, _)| id)
        });
        Some((Arrangement { focused, ..taken }, rect))
    }

    /// The arrangement with a terminal taken out of the grid and added to the end of the
    /// minimized bar. Its neighbours share its cells.
    #[must_use]
    pub(crate) fn minimize(&self, id: TerminalId) -> Option<Arrangement> {
        let (mut minimized, rect) = self.take_out(id)?;
        minimized.minimized.push((id, rect));
        Some(minimized)
    }

    /// The arrangement with a minimized terminal back on its old rectangle, cut out of the
    /// terminals that grew into it, or splitting the focused terminal when that isn't
    /// possible. The restored terminal gets the focus.
    ///
    /// # Errors
    ///
    /// Refuses a terminal that isn't minimized, and refuses as `Grid::restore` does.
    pub(crate) fn restore(&self, id: TerminalId) -> Result<Arrangement, Refusal> {
        let rect = self.minimized_rect(id).ok_or(Refusal::UnknownTerminal)?;
        let grid = self.grid.restore(id, rect, self.focused)?;
        Ok(Arrangement {
            grid,
            focused: Some(id),
            next_id: self.next_id,
            minimized: self.minimized_without(id),
            zoomed: false,
        })
    }

    /// The minimized terminals in the order of the minimized bar.
    pub(crate) fn minimized(&self) -> Vec<TerminalId> {
        self.minimized.iter().map(|(id, _)| *id).collect()
    }

    /// The rectangle a minimized terminal covered before it was minimized.
    pub(crate) fn minimized_rect(&self, id: TerminalId) -> Option<Rect> {
        self.minimized
            .iter()
            .find(|(minimized, _)| *minimized == id)
            .map(|(_, rect)| *rect)
    }

    /// The arrangement with the focus on terminal `id`, if it is on the grid.
    #[must_use]
    pub(crate) fn focus(&self, id: TerminalId) -> Option<Arrangement> {
        self.grid.rect(id).map(|_| Arrangement {
            focused: Some(id),
            // The window focuses the zoomed terminal again each time it gets the keyboard
            // back, such as after the palette, and that is no change.
            zoomed: self.zoomed && self.focused == Some(id),
            ..self.clone()
        })
    }

    /// The arrangement with the focus on the neighbour of the focused terminal in
    /// `direction`, if it has one.
    #[must_use]
    pub(crate) fn focus_towards(&self, direction: Direction) -> Option<Arrangement> {
        self.focus(self.neighbour(direction)?)
    }

    /// The arrangement with the focused terminal swapped with its neighbour. The focus stays
    /// with the terminal that moved.
    ///
    /// # Errors
    ///
    /// Refuses when no terminal has the focus or no neighbour lies in `direction`.
    pub(crate) fn swap_towards(&self, direction: Direction) -> Result<Arrangement, Refusal> {
        let focused = self.focused.ok_or(Refusal::UnknownTerminal)?;
        let neighbour = self.neighbour(direction).ok_or(Refusal::UnknownTerminal)?;
        self.swap(focused, neighbour)
    }

    /// The arrangement with the right or bottom edge of the focused terminal moved by one
    /// cell.
    ///
    /// # Errors
    ///
    /// Refuses when no terminal has the focus, and refuses as `Grid::resize` does.
    pub(crate) fn resize(&self, direction: Direction) -> Result<Arrangement, Refusal> {
        let focused = self.focused.ok_or(Refusal::UnknownTerminal)?;
        Ok(self.with_grid(self.grid.resize(focused, direction)?))
    }

    /// The arrangement with another number of columns and rows, as `Grid::set_size` gives.
    ///
    /// # Errors
    ///
    /// Refuses a size that the terminals don't fit at their smallest size.
    pub(crate) fn set_grid_size(&self, size: GridSize) -> Result<Arrangement, Refusal> {
        // The window asks for the size on every reload of the config file, and the zoomed
        // terminal covers the grid at any size.
        Ok(Arrangement {
            zoomed: self.zoomed,
            ..self.with_grid(self.grid.set_size(size)?)
        })
    }

    /// Why the grid isn't of the size `asked`, which the config file asks for. The window
    /// tries every size the config file asks for, so the grid differs from it only when the
    /// terminals don't fit.
    pub(crate) fn grid_problem(&self, asked: GridSize) -> Option<String> {
        let size = self.grid.size();
        (size != asked).then(|| {
            format!("The terminals don't fit on a grid of {asked} cells, so it stays {size}.")
        })
    }

    /// The arrangement with the terminals distributed evenly, as `Grid::distribute_evenly`
    /// does.
    #[must_use]
    pub(crate) fn distribute_evenly(&self) -> Arrangement {
        self.with_grid(self.grid.distribute_evenly())
    }

    /// The arrangement with `grid` in place of its grid.
    #[must_use]
    fn with_grid(&self, grid: Grid) -> Arrangement {
        Arrangement {
            grid,
            focused: self.focused,
            next_id: self.next_id,
            minimized: self.minimized.clone(),
            zoomed: false,
        }
    }

    /// The minimized bar without terminal `id`.
    fn minimized_without(&self, id: TerminalId) -> Vec<(TerminalId, Rect)> {
        self.minimized
            .iter()
            .filter(|(minimized, _)| *minimized != id)
            .copied()
            .collect()
    }

    fn neighbour(&self, direction: Direction) -> Option<TerminalId> {
        self.grid.neighbour(self.focused?, direction)
    }
}

mod drag;

#[cfg(test)]
mod tests;
