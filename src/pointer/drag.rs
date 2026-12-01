//! Mouse drags on the grid, from `docs/design.md`, section "Mouse": dragging an edge resizes
//! with snapping, and dragging a title onto another terminal swaps the two. This module is in
//! the pure core.

use super::{Area, Edge, snapped_line, terminal_at};
use crate::arrangement::Arrangement;
use crate::grid::TerminalId;

/// How far the pointer moves after a press on a title before the press becomes a drag.
const TITLE_DRAG_THRESHOLD: f32 = 3.;

/// A position in GPUI's logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Position {
    /// Pixels from the left.
    pub(crate) x: f32,
    /// Pixels from the top.
    pub(crate) y: f32,
}

/// A drag in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drag {
    Edge(Edge),
    Title {
        id: TerminalId,
        /// Where the press went down, in window coordinates.
        from: Position,
        /// Whether the pointer has moved far enough to count as a drag.
        moving: bool,
        /// The terminal under the pointer that the dragged one would swap with.
        target: Option<TerminalId>,
    },
}

/// What a move of the pointer changes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Moved {
    Nothing,
    Drag(Drag),
    /// A dragged edge moved.
    Arrangement(Arrangement),
}

impl Drag {
    /// A press on the title of terminal `id` at `from`, in window coordinates.
    pub(crate) fn title(id: TerminalId, from: Position) -> Drag {
        Drag::Title {
            id,
            from,
            moving: false,
            target: None,
        }
    }

    /// What a move of the pointer to `pointer` changes. Both positions are in window
    /// coordinates, and the grid shows on `area` with its top left corner at `origin`.
    pub(crate) fn moved(
        &self,
        arrangement: &Arrangement,
        area: Area,
        origin: Position,
        pointer: Position,
    ) -> Moved {
        let (x, y) = (pointer.x - origin.x, pointer.y - origin.y);
        match *self {
            Drag::Edge(edge) => {
                let line = snapped_line(arrangement.grid(), area, edge.side, x, y);
                arrangement
                    .move_edge_to(edge.id, edge.side, line)
                    .map_or(Moved::Nothing, Moved::Arrangement)
            }
            Drag::Title {
                id, from, moving, ..
            } => {
                let distance = (pointer.x - from.x).hypot(pointer.y - from.y);
                if !moving && distance < TITLE_DRAG_THRESHOLD {
                    return Moved::Nothing;
                }
                let under = terminal_at(arrangement.grid(), area, x, y);
                Moved::Drag(Drag::Title {
                    id,
                    from,
                    moving: true,
                    target: under.filter(|&under| under != id),
                })
            }
        }
    }

    /// The terminal that a dragged title would swap with, while the title moves.
    pub(crate) fn swap_target(&self) -> Option<TerminalId> {
        match *self {
            Drag::Title {
                moving: true,
                target,
                ..
            } => target,
            Drag::Title { .. } | Drag::Edge(_) => None,
        }
    }

    /// The arrangement after the release: a dragged title swaps with its target. `None` when
    /// the release changes nothing, and when the target left the grid during the drag.
    #[must_use]
    pub(crate) fn dropped(&self, arrangement: &Arrangement) -> Option<Arrangement> {
        let Drag::Title { id, .. } = *self else {
            return None;
        };
        arrangement.swap(id, self.swap_target()?).ok()
    }
}

#[cfg(test)]
mod tests;
