//! "Distribute evenly": equal widths and heights for the terminals of a grid, while each one
//! stays where it is. This module is in the pure core. `docs/design.md`, section "Grid and
//! terminals", holds the rule.

use std::collections::{BTreeMap, BTreeSet};

use super::{Axis, Grid, Rect, TerminalId};

impl Grid {
    /// The grid with equal widths and heights for the terminals, while each one stays where
    /// it is.
    ///
    /// The grid has no tree of rows and columns, so this finds them in the rectangles. A line
    /// that crosses the whole region without cutting a terminal divides it into slabs. Each
    /// slab gets space in proportion to the number of terminals it has side by side, and is
    /// then evened out on its own. A region that no line divides, such as four terminals in a
    /// pinwheel, gets an equal share for each terminal in its longest chain of terminals that
    /// lie one after the other. A hole inside such a region closes.
    ///
    /// No terminal ends up below the smallest size. A chain of terminals is never longer than
    /// the cells it covers divided by the smallest size, so each share is at least that large.
    #[must_use]
    pub(crate) fn distribute_evenly(&self) -> Grid {
        let ids: Vec<TerminalId> = self.terminals.keys().copied().collect();
        if ids.is_empty() {
            return self.clone();
        }
        let terminals: BTreeMap<TerminalId, Rect> =
            self.even_out(&ids, self.whole()).into_iter().collect();
        debug_assert!(
            terminals
                .values()
                .all(|rect| !rect.is_below_smallest_size())
        );
        Grid {
            size: self.size,
            terminals,
        }
        .filled()
    }

    /// The terminals `ids` placed evenly in `region`.
    fn even_out(&self, ids: &[TerminalId], region: Rect) -> Vec<(TerminalId, Rect)> {
        if let [id] = ids {
            return vec![(*id, region)];
        }
        let divided = [Axis::Columns, Axis::Rows]
            .into_iter()
            .map(|axis| (axis, self.slabs(ids, axis)))
            .find(|(_, slabs)| slabs.len() > 1);
        match divided {
            Some((axis, slabs)) => self.even_out_slabs(&slabs, axis, region),
            None => self.even_out_chains(ids, region),
        }
    }

    /// The terminals of `slabs` placed evenly in `region`. Each slab gets space along `axis`
    /// in proportion to the terminals it has side by side, and is evened out on its own.
    fn even_out_slabs(
        &self,
        slabs: &[Vec<TerminalId>],
        axis: Axis,
        region: Rect,
    ) -> Vec<(TerminalId, Rect)> {
        let weights: Vec<usize> = slabs
            .iter()
            .map(|slab| self.side_by_side(slab, axis))
            .collect();
        let units = split(axis.size(region), weights.iter().sum());
        let regions = weights
            .iter()
            .scan((0, axis.start(region)), |(used, start), weight| {
                let size = units[*used..*used + weight].iter().sum();
                let slab_region = axis.with_span(region, *start, size);
                (*used, *start) = (*used + weight, *start + size);
                Some(slab_region)
            });
        slabs
            .iter()
            .zip(regions)
            .flat_map(|(slab, slab_region)| self.even_out(slab, slab_region))
            .collect()
    }

    /// The terminals `ids` placed in `region` so that each terminal in their longest chain
    /// along either axis gets an equal share.
    fn even_out_chains(&self, ids: &[TerminalId], region: Rect) -> Vec<(TerminalId, Rect)> {
        let columns = self.even_edges(ids, Axis::Columns, region);
        let rows = self.even_edges(ids, Axis::Rows, region);
        ids.iter()
            .map(|id| {
                let old = self.terminals[id];
                let (x, right) = (columns[&old.x], columns[&old.right()]);
                let (y, bottom) = (rows[&old.y], rows[&old.bottom()]);
                let new = Rect {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                };
                (*id, new)
            })
            .collect()
    }

    /// Splits `ids` into groups along `axis`, so that a line across the other axis separates
    /// each group from the next without cutting a terminal.
    fn slabs(&self, ids: &[TerminalId], axis: Axis) -> Vec<Vec<TerminalId>> {
        let mut sorted = ids.to_vec();
        sorted.sort_by_key(|id| (axis.start(self.terminals[id]), *id));
        let (slabs, _) = sorted.into_iter().fold(
            (Vec::<Vec<TerminalId>>::new(), 0),
            |(mut slabs, end), id| {
                let rect = self.terminals[&id];
                match slabs.last_mut() {
                    Some(slab) if axis.start(rect) < end => slab.push(id),
                    _ => slabs.push(vec![id]),
                }
                (slabs, end.max(axis.end(rect)))
            },
        );
        slabs
    }

    /// How many terminals the group `ids` has side by side along `axis`, which is how many
    /// equal spaces it needs.
    fn side_by_side(&self, ids: &[TerminalId], axis: Axis) -> usize {
        if ids.len() == 1 {
            return 1;
        }
        let slabs = self.slabs(ids, axis);
        if slabs.len() > 1 {
            return slabs.iter().map(|slab| self.side_by_side(slab, axis)).sum();
        }
        let slabs = self.slabs(ids, axis.cross());
        if slabs.len() > 1 {
            return slabs
                .iter()
                .map(|slab| self.side_by_side(slab, axis))
                .max()
                .unwrap_or(1);
        }
        self.levels(ids, axis).values().copied().max().unwrap_or(1)
    }

    /// Gives each edge of the terminals `ids` along `axis` a level: the length of the longest
    /// chain of terminals that lie one after the other from the first edge up to it. A
    /// terminal always ends at least one level above where it starts, and an edge never has a
    /// lower level than an edge before it.
    fn levels(&self, ids: &[TerminalId], axis: Axis) -> BTreeMap<u16, usize> {
        let rects: Vec<Rect> = ids.iter().map(|id| self.terminals[id]).collect();
        let edges: BTreeSet<u16> = rects
            .iter()
            .flat_map(|rect| [axis.start(*rect), axis.end(*rect)])
            .collect();
        edges.into_iter().fold(BTreeMap::new(), |mut levels, edge| {
            let previous = levels.last_key_value().map_or(0, |(_, level)| *level);
            let level = rects
                .iter()
                .filter(|rect| axis.end(**rect) == edge)
                .map(|rect| levels[&axis.start(*rect)] + 1)
                .fold(previous, usize::max);
            levels.insert(edge, level);
            levels
        })
    }

    /// Maps each edge of the terminals `ids` along `axis` to a place in `region`, so that each
    /// level up adds an equal share of the region.
    fn even_edges(&self, ids: &[TerminalId], axis: Axis, region: Rect) -> BTreeMap<u16, u16> {
        let levels = self.levels(ids, axis);
        let top = levels.values().copied().max().unwrap_or(1);
        let start = axis.start(region);
        let places: Vec<u16> = std::iter::once(start)
            .chain(
                split(axis.size(region), top)
                    .into_iter()
                    .scan(start, |place, share| {
                        *place += share;
                        Some(*place)
                    }),
            )
            .collect();
        levels
            .into_iter()
            .map(|(edge, level)| (edge, places[level]))
            .collect()
    }
}

/// Splits `total` cells into `parts` sizes that differ by at most one cell, the larger first.
fn split(total: u16, parts: usize) -> Vec<u16> {
    let parts_u16 = u16::try_from(parts).unwrap_or(u16::MAX).max(1);
    let (base, remainder) = (total / parts_u16, total % parts_u16);
    (0..parts_u16)
        .map(|i| base + u16::from(i < remainder))
        .collect()
}

#[cfg(test)]
mod tests;
