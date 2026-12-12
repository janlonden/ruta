//! The grid: which rectangle of cells each terminal covers. This module is in the pure core.
//! `docs/design.md`, section "Grid and terminals", holds the rules it follows.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

/// The smallest width of a terminal, in cells.
const SMALLEST_WIDTH: u16 = 4;
/// The smallest height of a terminal, in cells.
const SMALLEST_HEIGHT: u16 = 2;
/// The largest number of columns or rows of a grid.
const LARGEST_SIDE: u16 = 200;

/// Names a terminal in the grid. The caller picks the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TerminalId(pub(crate) u64);

/// The number of columns and rows of a grid. Only `new` builds one, and it refuses a size
/// that can't hold one terminal of the smallest size, so every grid has room for a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct GridSize {
    columns: u16,
    rows: u16,
}

impl GridSize {
    /// The columns a grid may have.
    pub(crate) const COLUMNS: RangeInclusive<u16> = SMALLEST_WIDTH..=LARGEST_SIDE;
    /// The rows a grid may have.
    pub(crate) const ROWS: RangeInclusive<u16> = SMALLEST_HEIGHT..=LARGEST_SIDE;

    /// A size of `columns` by `rows` cells, or `None` when either is outside `COLUMNS` or
    /// `ROWS`.
    pub(crate) const fn new(columns: u16, rows: u16) -> Option<GridSize> {
        if columns < SMALLEST_WIDTH
            || columns > LARGEST_SIDE
            || rows < SMALLEST_HEIGHT
            || rows > LARGEST_SIDE
        {
            return None;
        }
        Some(GridSize { columns, rows })
    }

    /// This size with `columns` columns, or `None` as `new` gives.
    #[must_use]
    pub(crate) fn with_columns(self, columns: u16) -> Option<GridSize> {
        GridSize::new(columns, self.rows)
    }

    /// This size with `rows` rows, or `None` as `new` gives.
    #[must_use]
    pub(crate) fn with_rows(self, rows: u16) -> Option<GridSize> {
        GridSize::new(self.columns, rows)
    }

    /// The size with the most columns and rows a grid may have.
    pub(crate) const LARGEST: GridSize = GridSize {
        columns: LARGEST_SIDE,
        rows: LARGEST_SIDE,
    };

    /// The number of columns.
    #[cfg(test)]
    pub(crate) fn columns(self) -> u16 {
        self.columns
    }
}

impl std::fmt::Display for GridSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} by {}", self.columns, self.rows)
    }
}

/// A rectangle of whole cells. `x` counts columns from the left, `y` rows from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Rect {
    /// The left column.
    pub(crate) x: u16,
    /// The top row.
    pub(crate) y: u16,
    /// The width in columns.
    pub(crate) width: u16,
    /// The height in rows.
    pub(crate) height: u16,
}

impl Rect {
    /// The column boundary of the right side.
    pub(crate) fn right(self) -> u16 {
        self.x + self.width
    }

    /// The row boundary of the bottom side.
    pub(crate) fn bottom(self) -> u16 {
        self.y + self.height
    }

    /// The cell boundary that the side facing `side` lies on, counted in columns for the left
    /// and right sides and in rows for the top and bottom.
    pub(crate) fn edge(self, side: Direction) -> u16 {
        match side {
            Direction::Left => self.x,
            Direction::Right => self.right(),
            Direction::Up => self.y,
            Direction::Down => self.bottom(),
        }
    }

    /// The right and bottom sides as `right` and `bottom` give them, summed in u32, so a
    /// rectangle from a damaged state file can't overflow.
    fn wide_right_and_bottom(self) -> (u32, u32) {
        (
            u32::from(self.x) + u32::from(self.width),
            u32::from(self.y) + u32::from(self.height),
        )
    }

    /// Whether every cell of the rectangle lies on a grid of `size`.
    pub(crate) fn lies_in(self, size: GridSize) -> bool {
        let (right, bottom) = self.wide_right_and_bottom();
        right <= u32::from(size.columns) && bottom <= u32::from(size.rows)
    }

    fn overlaps(self, other: Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// The rectangle with each edge moved to the same share of a grid of `to` as it has of
    /// a grid of `from`, rounded to a cell, such as the rectangle of a minimized terminal
    /// when the grid size changes. It may come out below the smallest size or outside `to`
    /// when it lay outside `from`, and a restore then splits the focused terminal instead.
    #[must_use]
    pub(crate) fn scaled(self, from: GridSize, to: GridSize) -> Rect {
        let (right, bottom) = self.wide_right_and_bottom();
        let x = scaled_edge(self.x.into(), from.columns, to.columns);
        let right = scaled_edge(right, from.columns, to.columns);
        let y = scaled_edge(self.y.into(), from.rows, to.rows);
        let bottom = scaled_edge(bottom, from.rows, to.rows);
        Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    fn is_below_smallest_size(self) -> bool {
        self.width < SMALLEST_WIDTH || self.height < SMALLEST_HEIGHT
    }

    /// The rectangle with `hole` cut out of it, if it stays a rectangle of at least the
    /// smallest size. A rectangle that `hole` doesn't overlap stays as it is.
    fn without(self, hole: Rect) -> Option<Rect> {
        if !self.overlaps(hole) {
            return Some(self);
        }
        let covers_height = hole.y <= self.y && hole.bottom() >= self.bottom();
        let covers_width = hole.x <= self.x && hole.right() >= self.right();
        let cut = if covers_height && hole.x <= self.x && hole.right() < self.right() {
            Rect {
                x: hole.right(),
                width: self.right() - hole.right(),
                ..self
            }
        } else if covers_height && hole.x > self.x && hole.right() >= self.right() {
            Rect {
                width: hole.x - self.x,
                ..self
            }
        } else if covers_width && hole.y <= self.y && hole.bottom() < self.bottom() {
            Rect {
                y: hole.bottom(),
                height: self.bottom() - hole.bottom(),
                ..self
            }
        } else if covers_width && hole.y > self.y && hole.bottom() >= self.bottom() {
            Rect {
                height: hole.y - self.y,
                ..self
            }
        } else {
            return None;
        };
        (!cut.is_below_smallest_size()).then_some(cut)
    }
}

/// A direction in the grid, or the side of a terminal that faces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn opposite(self) -> Direction {
        match self {
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
        }
    }

    /// Whether the direction runs along the columns or the rows.
    pub(crate) fn axis(self) -> Axis {
        match self {
            Direction::Left | Direction::Right => Axis::Columns,
            Direction::Up | Direction::Down => Axis::Rows,
        }
    }
}

/// How a new terminal splits the focused terminal in half.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Split {
    /// Side by side when the terminal is at least as wide as it is high on screen, where each
    /// cell has the shape given, and one above the other otherwise.
    LongerSide(CellShape),
    SideBySide,
    OneAboveTheOther,
}

/// The size of one cell of the grid on screen, which decides a terminal's longer side
/// (`docs/design.md`, Grid and terminals). Only the ratio of the two sides matters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellShape {
    width: f32,
    height: f32,
}

impl CellShape {
    /// A cell as wide as it is high, for a placement before a window has a size, such as a
    /// launch's. It counts the longer side in cells.
    pub(crate) const SQUARE: CellShape = CellShape {
        width: 1.,
        height: 1.,
    };

    /// Whether a terminal of `rect` is at least as wide as it is high on screen.
    fn is_wide(self, rect: Rect) -> bool {
        f32::from(rect.width) * self.width >= f32::from(rect.height) * self.height
    }
}

/// Lets one piece of code handle widths and heights alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Columns,
    Rows,
}

impl Axis {
    /// The number of columns or rows of `grid`.
    pub(crate) fn length(self, grid: &Grid) -> u16 {
        match self {
            Axis::Columns => grid.size.columns,
            Axis::Rows => grid.size.rows,
        }
    }

    fn start(self, rect: Rect) -> u16 {
        match self {
            Axis::Columns => rect.x,
            Axis::Rows => rect.y,
        }
    }

    fn end(self, rect: Rect) -> u16 {
        match self {
            Axis::Columns => rect.right(),
            Axis::Rows => rect.bottom(),
        }
    }

    fn size(self, rect: Rect) -> u16 {
        self.end(rect) - self.start(rect)
    }

    fn cross_start(self, rect: Rect) -> u16 {
        self.cross().start(rect)
    }

    fn cross_end(self, rect: Rect) -> u16 {
        self.cross().end(rect)
    }

    fn cross(self) -> Axis {
        match self {
            Axis::Columns => Axis::Rows,
            Axis::Rows => Axis::Columns,
        }
    }

    fn smallest(self) -> u16 {
        match self {
            Axis::Columns => SMALLEST_WIDTH,
            Axis::Rows => SMALLEST_HEIGHT,
        }
    }

    /// `rect` with its start and size along this axis replaced.
    fn with_span(self, rect: Rect, start: u16, size: u16) -> Rect {
        match self {
            Axis::Columns => Rect {
                x: start,
                width: size,
                ..rect
            },
            Axis::Rows => Rect {
                y: start,
                height: size,
                ..rect
            },
        }
    }

    /// `rect` with its edge on `line` moved by `delta` cells. A rectangle with no edge on
    /// `line` along this axis stays as it is.
    fn with_edge_moved(
        self,
        rect: Rect,
        line: u16,
        delta: i32,
        length: u16,
    ) -> Result<Rect, Refusal> {
        let (start, end) = (i32::from(self.start(rect)), i32::from(self.end(rect)));
        let (start, end) = if self.end(rect) == line {
            (start, end.saturating_add(delta))
        } else if self.start(rect) == line {
            (start.saturating_add(delta), end)
        } else {
            return Ok(rect);
        };
        if start < 0 || end > i32::from(length) {
            return Err(Refusal::OutsideGrid);
        }
        if end <= start {
            return Err(Refusal::BelowSmallestSize);
        }
        let moved = self.with_span(rect, start as u16, (end - start) as u16);
        if moved.is_below_smallest_size() {
            return Err(Refusal::BelowSmallestSize);
        }
        Ok(moved)
    }
}

/// Why the grid refused a change. A refused change leaves the grid as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    UnknownTerminal,
    DuplicateTerminal,
    /// A terminal would be narrower than 4 cells or lower than 2.
    BelowSmallestSize,
    OutsideGrid,
    Overlap,
}

/// The rectangles of the terminals on a grid of whole cells. Each change returns a new grid
/// and leaves the old one as it was, so a refused change needs no undo.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    size: GridSize,
    terminals: BTreeMap<TerminalId, Rect>,
}

impl Grid {
    /// An empty grid of `size`.
    pub(crate) fn new(size: GridSize) -> Grid {
        Grid {
            size,
            terminals: BTreeMap::new(),
        }
    }

    /// A grid with terminals already placed, such as a saved arrangement.
    ///
    /// # Errors
    ///
    /// Refuses an id that comes twice, and a rectangle that lies outside the grid, is below
    /// the smallest size or overlaps another.
    pub(crate) fn with_terminals(
        size: GridSize,
        terminals: impl IntoIterator<Item = (TerminalId, Rect)>,
    ) -> Result<Grid, Refusal> {
        terminals
            .into_iter()
            .try_fold(Grid::new(size), |mut grid, (id, rect)| {
                if grid.terminals.contains_key(&id) {
                    return Err(Refusal::DuplicateTerminal);
                }
                grid.check_placement(rect)?;
                grid.terminals.insert(id, rect);
                Ok(grid)
            })
            .map(Grid::filled)
    }

    /// The number of columns and rows.
    pub(crate) fn size(&self) -> GridSize {
        self.size
    }

    /// The number of columns.
    pub(crate) fn columns(&self) -> u16 {
        self.size.columns
    }

    /// The number of rows.
    pub(crate) fn rows(&self) -> u16 {
        self.size.rows
    }

    /// The rectangle of terminal `id`, or `None` when it isn't on the grid.
    pub(crate) fn rect(&self, id: TerminalId) -> Option<Rect> {
        self.terminals.get(&id).copied()
    }

    /// The terminals in the grid and their rectangles, ordered by id.
    pub(crate) fn terminals(&self) -> impl Iterator<Item = (TerminalId, Rect)> + '_ {
        self.terminals.iter().map(|(id, rect)| (*id, *rect))
    }

    /// The terminal that covers the cell at `column` and `row`, or `None` over a hole.
    pub(crate) fn terminal_at(&self, column: u16, row: u16) -> Option<TerminalId> {
        self.terminals()
            .find(|(_, rect)| {
                rect.x <= column && column < rect.right() && rect.y <= row && row < rect.bottom()
            })
            .map(|(id, _)| id)
    }

    /// The grid with another number of columns and rows, and every rectangle scaled along.
    /// Each edge moves to the same share of the grid, rounded to a cell, unless that would
    /// make a terminal smaller than 4 by 2. Then the edge moves only as far as the smallest
    /// size allows.
    ///
    /// # Errors
    ///
    /// Refuses a size that the terminals don't fit at their smallest.
    pub(crate) fn set_size(&self, size: GridSize) -> Result<Grid, Refusal> {
        let empty = Grid::new(size);
        let x = self.scaled_edges(Axis::Columns, size.columns)?;
        let y = self.scaled_edges(Axis::Rows, size.rows)?;
        let terminals = self
            .terminals
            .iter()
            .map(|(id, rect)| {
                let scaled = Rect {
                    x: x[&rect.x],
                    y: y[&rect.y],
                    width: x[&rect.right()] - x[&rect.x],
                    height: y[&rect.bottom()] - y[&rect.y],
                };
                (*id, scaled)
            })
            .collect();
        Ok(Grid { terminals, ..empty }.filled())
    }

    /// Maps each edge along `axis` to its place on a grid `length` cells long. The places keep
    /// the order of the edges, and every terminal keeps at least the smallest size.
    fn scaled_edges(&self, axis: Axis, length: u16) -> Result<BTreeMap<u16, u16>, Refusal> {
        let old = axis.length(self);
        let smallest = axis.smallest();
        let edges: BTreeSet<u16> = self
            .terminals
            .values()
            .flat_map(|rect| [axis.start(*rect), axis.end(*rect)])
            .chain([0, old])
            .collect();
        // The lowest place each edge can take with every terminal before it at the smallest
        // size, and the highest place with every terminal after it at the smallest size.
        let lowest = edges.iter().fold(BTreeMap::new(), |mut lowest, &edge| {
            let previous = lowest.last_key_value().map_or(0, |(_, place)| *place);
            let place = self
                .ending_at(axis, edge)
                .map(|rect| lowest[&axis.start(rect)] + smallest)
                .fold(previous, u16::max);
            lowest.insert(edge, place);
            lowest
        });
        if lowest[&old] > length {
            return Err(Refusal::BelowSmallestSize);
        }
        let highest = edges
            .iter()
            .rev()
            .fold(BTreeMap::new(), |mut highest, &edge| {
                let next = highest
                    .first_key_value()
                    .map_or(length, |(_, place)| *place);
                let place = self
                    .starting_at(axis, edge)
                    .map(|rect| highest[&axis.end(rect)] - smallest)
                    .fold(next, u16::min);
                highest.insert(edge, place);
                highest
            });
        let places = edges.iter().fold(BTreeMap::new(), |mut places, &edge| {
            let previous = places.last_key_value().map_or(0, |(_, place)| *place);
            let share = scaled_edge(edge.into(), old, length);
            let after_terminals = self
                .ending_at(axis, edge)
                .map(|rect| places[&axis.start(rect)] + smallest)
                .max()
                .unwrap_or(0);
            let place = share
                .max(lowest[&edge])
                .max(previous)
                .max(after_terminals)
                .min(highest[&edge]);
            places.insert(edge, place);
            places
        });
        Ok(places)
    }

    /// The rectangles of the terminals that end on `edge` along `axis`.
    fn ending_at(&self, axis: Axis, edge: u16) -> impl Iterator<Item = Rect> + '_ {
        self.terminals
            .values()
            .copied()
            .filter(move |rect| axis.end(*rect) == edge)
    }

    /// The rectangles of the terminals that start on `edge` along `axis`.
    fn starting_at(&self, axis: Axis, edge: u16) -> impl Iterator<Item = Rect> + '_ {
        self.terminals
            .values()
            .copied()
            .filter(move |rect| axis.start(*rect) == edge)
    }

    /// The shape of a cell when the grid is drawn `width` by `height` pixels.
    #[must_use]
    pub(crate) fn cell_shape(&self, width: f32, height: f32) -> CellShape {
        CellShape {
            width: width / f32::from(self.size.columns),
            height: height / f32::from(self.size.rows),
        }
    }

    /// The grid with a new terminal. In an empty grid it covers the whole grid. Otherwise it
    /// takes the largest hole, and with no hole it splits the focused terminal in half along
    /// its longer side on screen, with cells of the shape `cell_shape`, and takes the right or
    /// bottom half.
    ///
    /// # Errors
    ///
    /// Refuses as `split` does.
    pub(crate) fn add(
        &self,
        id: TerminalId,
        focused: Option<TerminalId>,
        cell_shape: CellShape,
    ) -> Result<Grid, Refusal> {
        self.split(id, focused, Split::LongerSide(cell_shape))
    }

    /// The grid with a new terminal as `add` places it, but with the focused terminal split
    /// as `split` says. Only `Split::LongerSide` fills a hole first, because the design gives
    /// a hole to the next "new terminal". The two other splits name the focused terminal as
    /// the one to split.
    ///
    /// # Errors
    ///
    /// Refuses an id that is already in the grid, a focused terminal that isn't in it, and a
    /// split whose halves would be below the smallest size.
    pub(crate) fn split(
        &self,
        id: TerminalId,
        focused: Option<TerminalId>,
        split: Split,
    ) -> Result<Grid, Refusal> {
        if self.terminals.contains_key(&id) {
            return Err(Refusal::DuplicateTerminal);
        }
        if self.terminals.is_empty() {
            return Ok(self.with([(id, self.whole())]));
        }
        if matches!(split, Split::LongerSide(_))
            && let Some(hole) = self.largest_hole()
        {
            return Ok(self.with([(id, hole)]).filled());
        }
        let focused_id = focused.ok_or(Refusal::UnknownTerminal)?;
        let old = self.rect(focused_id).ok_or(Refusal::UnknownTerminal)?;
        let side_by_side = match split {
            Split::LongerSide(cell) => cell.is_wide(old),
            Split::SideBySide => true,
            Split::OneAboveTheOther => false,
        };
        let (kept, new) = if side_by_side {
            let new_width = old.width / 2;
            (
                Rect {
                    width: old.width - new_width,
                    ..old
                },
                Rect {
                    x: old.right() - new_width,
                    width: new_width,
                    ..old
                },
            )
        } else {
            let new_height = old.height / 2;
            (
                Rect {
                    height: old.height - new_height,
                    ..old
                },
                Rect {
                    y: old.bottom() - new_height,
                    height: new_height,
                    ..old
                },
            )
        };
        if new.is_below_smallest_size() {
            return Err(Refusal::BelowSmallestSize);
        }
        // A hole too small for a new terminal may border one of the halves.
        Ok(self.with([(focused_id, kept), (id, new)]).filled())
    }

    /// The grid without a terminal, and the rectangle the terminal covered. The other
    /// terminals grow into its cells.
    #[must_use]
    pub(crate) fn remove(&self, id: TerminalId) -> Option<(Grid, Rect)> {
        let mut grid = self.clone();
        let rect = grid.terminals.remove(&id)?;
        Some((grid.filled(), rect))
    }

    /// The grid with a terminal back at `old`, the rectangle it covered, cut out of the
    /// terminals that grew into it. When that isn't possible, it places the terminal as `add`
    /// does with cells of the shape `cell_shape`.
    ///
    /// # Errors
    ///
    /// Refuses an id that is already in the grid, and refuses as `add` does.
    pub(crate) fn restore(
        &self,
        id: TerminalId,
        old: Rect,
        focused: Option<TerminalId>,
        cell_shape: CellShape,
    ) -> Result<Grid, Refusal> {
        if self.terminals.contains_key(&id) {
            return Err(Refusal::DuplicateTerminal);
        }
        match self.cut_out(old) {
            Some(cut) => Ok(cut.with([(id, old)]).filled()),
            None => self.add(id, focused, cell_shape),
        }
    }

    /// The grid with `hole` cut out of the terminals, if each one that overlaps it stays a
    /// rectangle of at least the smallest size.
    #[must_use]
    fn cut_out(&self, hole: Rect) -> Option<Grid> {
        if !hole.lies_in(self.size) || hole.is_below_smallest_size() {
            return None;
        }
        let terminals = self
            .terminals
            .iter()
            .map(|(id, rect)| Some((*id, rect.without(hole)?)))
            .collect::<Option<_>>()?;
        Some(Grid {
            size: self.size,
            terminals,
        })
    }

    /// The grid with the right edge of a terminal moved one cell for `Left` or `Right`, or
    /// its bottom edge for `Up` or `Down`, in `direction`. When that edge is the border of
    /// the grid, the left or top edge moves instead, still in `direction`, so a terminal at
    /// the right or bottom border grows with `Left` or `Up`.
    ///
    /// # Errors
    ///
    /// Refuses as `move_edge` does.
    pub(crate) fn resize(&self, id: TerminalId, direction: Direction) -> Result<Grid, Refusal> {
        let rect = self.rect(id).ok_or(Refusal::UnknownTerminal)?;
        let (side, delta) = match direction {
            Direction::Right => (Direction::Right, 1),
            Direction::Left => (Direction::Right, -1),
            Direction::Down => (Direction::Down, 1),
            Direction::Up => (Direction::Down, -1),
        };
        if rect.edge(side) == side.axis().length(self) {
            self.move_edge(id, side.opposite(), delta)
        } else {
            self.move_edge(id, side, delta)
        }
    }

    /// The grid with one edge of a terminal moved by `delta` cells, to the right or down when
    /// `delta` is positive. The edge extends over every terminal that must move with it for
    /// all of them to stay rectangles.
    ///
    /// A drag runs this for every cell the pointer crosses, so it copies the rectangles once,
    /// into the new grid, and allocates nothing else.
    ///
    /// # Errors
    ///
    /// Refuses a terminal that isn't in the grid, an edge on the border of the grid, and a
    /// move that would push a terminal outside the grid, below the smallest size or over
    /// another.
    pub(crate) fn move_edge(
        &self,
        id: TerminalId,
        side: Direction,
        delta: i32,
    ) -> Result<Grid, Refusal> {
        let rect = self.rect(id).ok_or(Refusal::UnknownTerminal)?;
        let axis = side.axis();
        let line = rect.edge(side);
        let length = axis.length(self);
        if line == 0 || line == length {
            return Err(Refusal::OutsideGrid);
        }
        let (from, to) = self.edge_extent(axis, line, rect);
        let terminals: BTreeMap<TerminalId, Rect> = self
            .terminals
            .iter()
            .map(|(other, rect)| {
                let alongside = axis.cross_start(*rect) < to && from < axis.cross_end(*rect);
                let moved = if alongside {
                    axis.with_edge_moved(*rect, line, delta, length)?
                } else {
                    *rect
                };
                Ok((*other, moved))
            })
            .collect::<Result<_, Refusal>>()?;
        let overlap = terminals.values().enumerate().any(|(index, rect)| {
            terminals
                .values()
                .skip(index + 1)
                .any(|other| rect.overlaps(*other))
        });
        if overlap {
            return Err(Refusal::Overlap);
        }
        Ok(Grid {
            size: self.size,
            terminals,
        }
        .filled())
    }

    /// Where the edge of `rect` on `line` along `axis` starts and ends across the axis, once it
    /// extends over every terminal that must move with it for all of them to stay rectangles.
    fn edge_extent(&self, axis: Axis, line: u16, rect: Rect) -> (u16, u16) {
        let extended = |(from, to): (u16, u16)| {
            self.ending_at(axis, line)
                .chain(self.starting_at(axis, line))
                .map(|other| (axis.cross_start(other), axis.cross_end(other)))
                .filter(|(start, end)| *start < to && from < *end)
                .fold((from, to), |(from, to), (start, end)| {
                    (from.min(start), to.max(end))
                })
        };
        let start = (axis.cross_start(rect), axis.cross_end(rect));
        std::iter::successors(Some(start), |extent| {
            let next = extended(*extent);
            (next != *extent).then_some(next)
        })
        .last()
        .unwrap_or(start)
    }

    /// The grid with the rectangles of two terminals exchanged.
    ///
    /// # Errors
    ///
    /// Refuses when either terminal isn't in the grid.
    pub(crate) fn swap(&self, a: TerminalId, b: TerminalId) -> Result<Grid, Refusal> {
        let rect_a = self.rect(a).ok_or(Refusal::UnknownTerminal)?;
        let rect_b = self.rect(b).ok_or(Refusal::UnknownTerminal)?;
        Ok(self.with([(a, rect_b), (b, rect_a)]))
    }

    /// The nearest terminal in `direction`. Among terminals at the same distance, one that
    /// lies alongside the terminal wins over one that lies diagonally, and then the one whose
    /// top or left edge is closest to the terminal's own.
    pub(crate) fn neighbour(&self, id: TerminalId, direction: Direction) -> Option<TerminalId> {
        let rect = self.rect(id)?;
        let axis = direction.axis();
        let cross = axis.cross();
        let (start, end) = (i32::from(axis.start(rect)), i32::from(axis.end(rect)));
        self.terminals
            .iter()
            .filter(|(other_id, _)| **other_id != id)
            .filter_map(|(other_id, other)| {
                let gap = match direction {
                    Direction::Right | Direction::Down => i32::from(axis.start(*other)) - end,
                    Direction::Left | Direction::Up => start - i32::from(axis.end(*other)),
                };
                if gap < 0 {
                    return None;
                }
                let alongside =
                    cross.start(*other) < cross.end(rect) && cross.start(rect) < cross.end(*other);
                let offset = cross.start(*other).abs_diff(cross.start(rect));
                Some(((gap, !alongside, offset), *other_id))
            })
            .min()
            .map(|(_, other_id)| other_id)
    }

    /// The grid with the terminals grown into empty cells. The smallest terminal that can
    /// grow takes one row or column of cells, and the search repeats, so two neighbours of a
    /// hole share it.
    #[must_use]
    fn filled(mut self) -> Grid {
        while let Some((id, grown)) = self.next_growth() {
            self.terminals.insert(id, grown);
        }
        self
    }

    /// The smallest terminal that can grow by a row or column of empty cells, and its
    /// rectangle grown. Of two terminals of the same area, the one with the lower id grows.
    fn next_growth(&self) -> Option<(TerminalId, Rect)> {
        self.terminals
            .iter()
            .filter_map(|(id, rect)| Some((area(*rect), *id, self.grown(*id, *rect)?)))
            .min_by_key(|(area, id, _)| (*area, *id))
            .map(|(_, id, grown)| (id, grown))
    }

    /// `rect` of terminal `id` grown by one column or row into empty cells, if it can grow.
    fn grown(&self, id: TerminalId, rect: Rect) -> Option<Rect> {
        let candidates = [
            Some(Rect {
                width: rect.width + 1,
                ..rect
            }),
            rect.x.checked_sub(1).map(|x| Rect {
                x,
                width: rect.width + 1,
                ..rect
            }),
            Some(Rect {
                height: rect.height + 1,
                ..rect
            }),
            rect.y.checked_sub(1).map(|y| Rect {
                y,
                height: rect.height + 1,
                ..rect
            }),
        ];
        candidates
            .into_iter()
            .flatten()
            .find(|grown| self.is_free(*grown, Some(id)))
    }

    /// The grid with the rectangles of `terminals` put in, over those of the same ids.
    #[must_use]
    fn with(&self, terminals: impl IntoIterator<Item = (TerminalId, Rect)>) -> Grid {
        let mut grid = self.clone();
        grid.terminals.extend(terminals);
        grid
    }

    /// Whether `rect` lies inside the grid and overlaps no terminal other than `except`.
    fn is_free(&self, rect: Rect, except: Option<TerminalId>) -> bool {
        rect.lies_in(self.size)
            && self
                .terminals
                .iter()
                .all(|(id, other)| Some(*id) == except || !other.overlaps(rect))
    }

    /// The largest empty rectangle that a terminal can cover, if any. Of two holes of the
    /// same area, the one that comes first from the top left wins.
    fn largest_hole(&self) -> Option<Rect> {
        let GridSize { columns, rows } = self.size;
        (0..rows)
            .flat_map(|y| (0..columns).map(move |x| (x, y)))
            .flat_map(|(x, y)| (1..=rows - y).map(move |height| (x, y, height)))
            .flat_map(|(x, y, height)| {
                (1..=columns - x)
                    .map(move |width| Rect {
                        x,
                        y,
                        width,
                        height,
                    })
                    .take_while(|rect| self.is_free(*rect, None))
            })
            .filter(|rect| !rect.is_below_smallest_size())
            .min_by_key(|rect| Reverse(area(*rect)))
    }

    /// The rectangle of every cell of the grid.
    pub(crate) fn whole(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.size.columns,
            height: self.size.rows,
        }
    }

    fn check_placement(&self, rect: Rect) -> Result<(), Refusal> {
        if !rect.lies_in(self.size) {
            return Err(Refusal::OutsideGrid);
        }
        if rect.is_below_smallest_size() {
            return Err(Refusal::BelowSmallestSize);
        }
        if self.terminals.values().any(|other| other.overlaps(rect)) {
            return Err(Refusal::Overlap);
        }
        Ok(())
    }
}

/// The place of `edge` of a grid `old` cells long on a grid `length` cells long, rounded to
/// the nearest cell. An edge beyond `old` gives at most `u16::MAX`, so the places of a
/// rectangle's two edges keep their order and their difference fits a `u16`.
fn scaled_edge(edge: u32, old: u16, length: u16) -> u16 {
    let old = u32::from(old);
    let place = (edge * u32::from(length) + old / 2) / old;
    u16::try_from(place).unwrap_or(u16::MAX)
}

fn area(rect: Rect) -> u32 {
    u32::from(rect.width) * u32::from(rect.height)
}

mod even;

#[cfg(test)]
pub(crate) mod tests;
