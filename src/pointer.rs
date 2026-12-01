//! Maps a pointer position over the grid to an edge, a cell or a terminal. This module is in
//! the pure core. Positions are GPUI's logical pixels as plain numbers, relative to the top
//! left corner of the area that shows the grid.

use crate::grid::{Axis, Direction, Grid, Rect, TerminalId};

mod drag;

pub(crate) use drag::{Drag, Moved, Position};

/// The size of the area that shows the grid, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    /// The width in pixels.
    pub(crate) width: f32,
    /// The height in pixels.
    pub(crate) height: f32,
}

/// One side of a terminal, which a drag moves with `Grid::move_edge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    /// The terminal.
    pub(crate) id: TerminalId,
    /// The side of the terminal.
    pub(crate) side: Direction,
}

/// The edge a press at a position would drag: an edge of a terminal that is not on the border
/// of the grid, within `reach` pixels. Where two edges meet, the nearer one wins.
pub(crate) fn edge_at(grid: &Grid, area: Area, x: f32, y: f32, reach: f32) -> Option<Edge> {
    edge_zones(grid, area, reach)
        .into_iter()
        .filter(|(_, zone)| zone.contains(x, y))
        .map(|(edge, zone)| {
            let distance = match edge.side.axis() {
                Axis::Columns => (x - zone.x - zone.width / 2.).abs(),
                Axis::Rows => (y - zone.y - zone.height / 2.).abs(),
            };
            (edge, distance)
        })
        .min_by(|(_, first), (_, second)| first.total_cmp(second))
        .map(|(edge, _)| edge)
}

/// The cell boundary nearest to a position, counted in columns for a left or right edge and
/// in rows for a top or bottom edge. A drag moves the edge to this line.
fn snapped_line(grid: &Grid, area: Area, side: Direction, x: f32, y: f32) -> u16 {
    let axis = side.axis();
    let (position, length) = match axis {
        Axis::Columns => (x, area.width),
        Axis::Rows => (y, area.height),
    };
    let cells = f32::from(axis.length(grid));
    (position / length * cells).round().clamp(0., cells) as u16
}

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zone {
    /// The left side, in pixels.
    pub(crate) x: f32,
    /// The top side, in pixels.
    pub(crate) y: f32,
    /// The width in pixels.
    pub(crate) width: f32,
    /// The height in pixels.
    pub(crate) height: f32,
}

impl Zone {
    fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }
}

/// The band within `reach` pixels of each edge that a drag can move, along the whole side of
/// its terminal. The right and bottom edges come first, then the left and top edges, which
/// overlap them except beside a hole.
pub(crate) fn edge_zones(grid: &Grid, area: Area, reach: f32) -> Vec<(Edge, Zone)> {
    let cell = Area {
        width: area.width / f32::from(grid.columns()),
        height: area.height / f32::from(grid.rows()),
    };
    [
        [Direction::Right, Direction::Down],
        [Direction::Left, Direction::Up],
    ]
    .into_iter()
    .flat_map(|sides| {
        grid.terminals()
            .flat_map(move |(id, rect)| sides.map(|side| (Edge { id, side }, rect)))
    })
    .filter(|(edge, rect)| {
        let line = rect.edge(edge.side);
        line != 0 && line != edge.side.axis().length(grid)
    })
    .map(|(edge, rect)| (edge, edge_zone(rect, edge.side, cell, reach)))
    .collect()
}

/// The band within `reach` pixels of the side of `rect` that faces `side`, where `cell` is
/// the size of one cell.
fn edge_zone(rect: Rect, side: Direction, cell: Area, reach: f32) -> Zone {
    let line = f32::from(rect.edge(side));
    match side.axis() {
        Axis::Columns => Zone {
            x: line * cell.width - reach,
            y: f32::from(rect.y) * cell.height,
            width: 2. * reach,
            height: f32::from(rect.height) * cell.height,
        },
        Axis::Rows => Zone {
            x: f32::from(rect.x) * cell.width,
            y: line * cell.height - reach,
            width: f32::from(rect.width) * cell.width,
            height: 2. * reach,
        },
    }
}

/// The terminal under a position, or `None` over a hole or outside the area.
pub(crate) fn terminal_at(grid: &Grid, area: Area, x: f32, y: f32) -> Option<TerminalId> {
    let (column, row) = cell_at(grid, area, x, y)?;
    grid.terminal_at(column, row)
}

/// The column and row of the cell under a position, or `None` outside the area.
fn cell_at(grid: &Grid, area: Area, x: f32, y: f32) -> Option<(u16, u16)> {
    if !(0. ..area.width).contains(&x) || !(0. ..area.height).contains(&y) {
        return None;
    }
    let column = (x / area.width * f32::from(grid.columns())).floor() as u16;
    let row = (y / area.height * f32::from(grid.rows())).floor() as u16;
    Some((column, row))
}

#[cfg(test)]
pub(crate) mod tests;
