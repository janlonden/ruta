//! Tests of the arrangement: splits, closing, minimizing, restoring, focus, swaps and resizes,
//! and a test that runs thousands of random commands.

use std::collections::BTreeSet;

use super::*;
use crate::config::NOTIFY_AFTER;
use crate::grid::Split;
use crate::grid::tests::{check_rules, rect};
use crate::status::{Found, Round};
use crate::testing::Random;

fn arrangement() -> Arrangement {
    Arrangement::new(GridSize::new(24, 12).unwrap())
}

/// The arrangement after a poll of an active window that finds the command in the foreground
/// of each terminal in `commands` and no OSC 133 marks, with the default threshold.
pub(crate) fn poll_commands(
    arrangement: &Arrangement,
    commands: &[(TerminalId, Option<&str>)],
) -> Option<Arrangement> {
    let found: Vec<(TerminalId, Found)> = commands
        .iter()
        .map(|&(id, command)| {
            let found = Found {
                command,
                command_start: None,
                last_ended: None,
            };
            (id, found)
        })
        .collect();
    let round = Round {
        now: std::time::Instant::now(),
        notify_after: NOTIFY_AFTER,
    };
    arrangement.poll(&found, true, round)
}

#[test]
fn a_grid_of_the_size_the_config_file_asks_for_has_no_problem() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(
        arrangement.grid_problem(GridSize::new(24, 12).unwrap()),
        None
    );
}

#[test]
fn a_grid_that_kept_its_size_says_why() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(
        arrangement
            .grid_problem(GridSize::new(30, 15).unwrap())
            .as_deref(),
        Some("The terminals don't fit on a grid of 30 by 15 cells, so it stays 24 by 12.")
    );
}

#[test]
fn the_first_terminal_covers_the_grid_and_has_the_focus() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 12)));
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn a_new_terminal_splits_the_focused_one_and_takes_the_focus() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_ne!(first, second);
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 12, 12)));
    assert_eq!(arrangement.grid().rect(second), Some(rect(12, 0, 12, 12)));
    assert_eq!(arrangement.focused(), Some(second));

    let arrangement = arrangement.focus(first).unwrap();
    let (arrangement, third) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.grid().rect(third), Some(rect(6, 0, 6, 12)));
}

#[test]
fn a_refused_new_terminal_keeps_the_arrangement() {
    let arrangement = Arrangement::new(GridSize::new(8, 2).unwrap());
    let (arrangement, first) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_eq!(
        arrangement.open(CellShape::SQUARE),
        Err(Refusal::BelowSmallestSize)
    );
    assert_eq!(arrangement.focused(), Some(second));
    assert_eq!(arrangement.grid().terminals().count(), 2);
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 4, 2)));
}

#[test]
fn ids_are_not_reused_after_a_close() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.close(second).unwrap();
    let (_, third) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_ne!(third, second);
    assert_ne!(third, first);
}

#[test]
fn closing_the_focused_terminal_focuses_the_one_that_took_its_place() {
    // 1 | 2
    // --+--
    //   3
    let arrangement = Arrangement::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [
            (TerminalId(1), rect(0, 0, 12, 6)),
            (TerminalId(2), rect(12, 0, 12, 6)),
            (TerminalId(3), rect(0, 6, 24, 6)),
        ],
        Some(TerminalId(2)),
    )
    .unwrap();
    let arrangement = arrangement.close(TerminalId(2)).unwrap();
    // Terminal 1 grows right into the cells of terminal 2.
    assert_eq!(
        arrangement.grid().rect(TerminalId(1)),
        Some(rect(0, 0, 24, 6))
    );
    assert_eq!(arrangement.focused(), Some(TerminalId(1)));
}

#[test]
fn closing_a_terminal_without_the_focus_keeps_the_focus() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.focus(first).unwrap();
    let arrangement = arrangement.close(second).unwrap();
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![(first, rect(0, 0, 24, 12))]
    );
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn closing_the_last_terminal_leaves_no_focus() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.close(first).unwrap();
    assert_eq!(arrangement.focused(), None);
    assert!(arrangement.is_empty());
}

#[test]
fn closing_an_unknown_terminal_changes_nothing() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.close(TerminalId(99)), None);
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn focus_moves_to_the_neighbour_in_a_direction() {
    let (arrangement, left) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.focus_towards(Direction::Left).unwrap();
    assert_eq!(arrangement.focused(), Some(left));
    assert_eq!(arrangement.focus_towards(Direction::Left), None);
    assert_eq!(arrangement.focused(), Some(left));
    let arrangement = arrangement.focus_towards(Direction::Right).unwrap();
    assert_eq!(arrangement.focused(), Some(right));
}

#[test]
fn focusing_an_unknown_terminal_changes_nothing() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.focus(TerminalId(99)), None);
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn swap_moves_the_focused_terminal_and_it_keeps_the_focus() {
    let (arrangement, left) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.swap_towards(Direction::Left).unwrap();
    assert_eq!(arrangement.grid().rect(right), Some(rect(0, 0, 12, 12)));
    assert_eq!(arrangement.grid().rect(left), Some(rect(12, 0, 12, 12)));
    assert_eq!(arrangement.focused(), Some(right));
}

#[test]
fn swap_without_a_neighbour_is_refused() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(
        arrangement.swap_towards(Direction::Up),
        Err(Refusal::UnknownTerminal)
    );
}

#[test]
fn resize_moves_the_right_or_bottom_edge_of_the_focused_terminal() {
    let (arrangement, left) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.focus(left).unwrap();
    let arrangement = arrangement.resize(Direction::Right).unwrap();
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 13, 12)));
    assert_eq!(arrangement.grid().rect(right), Some(rect(13, 0, 11, 12)));
}

#[test]
fn commands_in_an_empty_arrangement_are_refused() {
    let arrangement = arrangement();
    assert_eq!(arrangement.focus_towards(Direction::Left), None);
    assert_eq!(
        arrangement.swap_towards(Direction::Left),
        Err(Refusal::UnknownTerminal)
    );
    assert_eq!(
        arrangement.resize(Direction::Left),
        Err(Refusal::UnknownTerminal)
    );
}

#[test]
fn distribute_evenly_gives_equal_widths() {
    let (arrangement, a) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, b) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.resize(Direction::Left).unwrap();
    let arrangement = arrangement.distribute_evenly();
    assert_eq!(arrangement.grid().rect(a), Some(rect(0, 0, 12, 12)));
    assert_eq!(arrangement.grid().rect(b), Some(rect(12, 0, 12, 12)));
}

#[test]
fn minimizing_takes_a_terminal_out_of_the_grid_and_lists_it() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.minimize(second, None).unwrap();
    assert_eq!(arrangement.grid().rect(second), None);
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 12)));
    assert_eq!(arrangement.minimized(), &[second]);
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn restoring_returns_every_terminal_to_its_earlier_rectangle_and_focuses_it() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, third) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.focus(first).unwrap();
    let (arrangement, fourth) = arrangement.open(CellShape::SQUARE).unwrap();
    let before: Vec<_> = arrangement.grid().terminals().collect();

    let arrangement = arrangement.minimize(second, None).unwrap();
    let arrangement = arrangement.focus(first).unwrap();
    let arrangement = arrangement.restore(second, CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.grid().terminals().collect::<Vec<_>>(), before);
    assert_eq!(arrangement.focused(), Some(second));
    assert_eq!(arrangement.minimized(), Vec::new());
    let _ = (third, fourth);
}

#[test]
fn the_last_terminal_can_be_minimized_and_restored() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.minimize(first, None).unwrap();
    assert_eq!(arrangement.grid().terminals().count(), 0);
    assert_eq!(arrangement.focused(), None);
    assert!(!arrangement.is_empty());

    let arrangement = arrangement.restore(first, CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 12)));
}

#[test]
fn closing_a_minimized_terminal_takes_it_off_the_minimized_bar() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.minimize(second, None).unwrap();
    let arrangement = arrangement.close(second).unwrap();
    assert_eq!(arrangement.minimized(), Vec::new());
    assert_eq!(
        arrangement.restore(second, CellShape::SQUARE),
        Err(Refusal::UnknownTerminal)
    );
    assert_eq!(arrangement.focused(), Some(first));
}

#[test]
fn a_saved_minimized_terminal_restores_to_its_rectangle_and_new_ids_come_after_it() {
    let arrangement = Arrangement::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(TerminalId(1), rect(0, 0, 24, 12))],
        Some(TerminalId(1)),
    )
    .unwrap()
    .with_minimized([(TerminalId(7), rect(12, 0, 12, 12))]);
    assert_eq!(arrangement.minimized(), vec![TerminalId(7)]);
    assert_eq!(
        arrangement.minimized_rect(TerminalId(7)),
        Some(rect(12, 0, 12, 12))
    );

    let (arrangement, new) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_eq!(new, TerminalId(8));

    let arrangement = arrangement.close(new).unwrap();
    let arrangement = arrangement
        .restore(TerminalId(7), CellShape::SQUARE)
        .unwrap();
    assert_eq!(
        arrangement.grid().rect(TerminalId(7)),
        Some(rect(12, 0, 12, 12))
    );
    assert_eq!(arrangement.minimized_rect(TerminalId(7)), None);
}

#[test]
fn a_minimized_terminal_restores_to_the_same_share_of_a_grid_with_twice_the_columns() {
    // Two terminals on the left half, so a restore that falls back to a split gives a
    // quarter of the grid and not the right half.
    let (arrangement, top) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, _) = arrangement
        .focus(top)
        .unwrap()
        .split(Split::OneAboveTheOther)
        .unwrap();
    let arrangement = arrangement
        .minimize(right, None)
        .unwrap()
        .set_grid_size(GridSize::new(48, 12).unwrap())
        .unwrap();
    let arrangement = arrangement.restore(right, CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.grid().rect(right), Some(rect(24, 0, 24, 12)));
}

#[test]
fn a_minimized_terminal_that_scales_below_the_smallest_size_restores_as_a_split() {
    // On 8 of 25 columns, columns 9 to 13 become 3 to 4, one cell wide.
    let arrangement = Arrangement::with_terminals(
        GridSize::new(25, 12).unwrap(),
        [(TerminalId(1), rect(0, 0, 25, 12))],
        Some(TerminalId(1)),
    )
    .unwrap()
    .with_minimized([(TerminalId(2), rect(9, 0, 4, 12))])
    .set_grid_size(GridSize::new(8, 12).unwrap())
    .unwrap();
    let arrangement = arrangement
        .restore(TerminalId(2), CellShape::SQUARE)
        .unwrap();
    assert_eq!(
        arrangement.grid().terminals().collect::<Vec<_>>(),
        vec![
            (TerminalId(1), rect(0, 0, 8, 6)),
            (TerminalId(2), rect(0, 6, 8, 6))
        ]
    );
}

#[test]
fn a_split_side_by_side_gives_the_new_terminal_the_right_half_and_the_focus() {
    let arrangement = Arrangement::new(GridSize::new(12, 24).unwrap());
    // The first terminal is higher than wide, so "new terminal" would stack the halves.
    let (arrangement, first) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.split(Split::SideBySide).unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 6, 24)));
    assert_eq!(arrangement.grid().rect(second), Some(rect(6, 0, 6, 24)));
    assert_eq!(arrangement.focused(), Some(second));
}

#[test]
fn a_split_one_above_the_other_stacks_the_halves_even_when_the_terminal_is_wider() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.split(Split::OneAboveTheOther).unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 6)));
    assert_eq!(arrangement.grid().rect(second), Some(rect(0, 6, 24, 6)));
    assert_eq!(arrangement.focused(), Some(second));
}

#[test]
fn a_split_below_the_smallest_size_is_refused_and_keeps_the_arrangement() {
    let arrangement = Arrangement::new(GridSize::new(24, 3).unwrap());
    let (arrangement, first) = arrangement.open(CellShape::SQUARE).unwrap();
    assert_eq!(
        arrangement.split(Split::OneAboveTheOther),
        Err(Refusal::BelowSmallestSize)
    );
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 3)));
    assert_eq!(arrangement.focused(), Some(first));
}

/// The ids of the terminals on the grid.
fn on_grid(arrangement: &Arrangement) -> Vec<TerminalId> {
    arrangement.grid().terminals().map(|(id, _)| id).collect()
}

#[test]
fn thousands_of_random_commands_keep_every_terminal_once_the_focus_on_the_grid_and_the_zoom_on_the_focus()
 {
    let directions = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];
    let splits = [
        Split::LongerSide(CellShape::SQUARE),
        Split::SideBySide,
        Split::OneAboveTheOther,
    ];
    let sizes = [(24, 12), (24, 12), (13, 7), (40, 20), (8, 4)];
    let steps = crate::testing::cases(1000, 3000);
    for (seed, (columns, rows)) in sizes.into_iter().enumerate() {
        let mut random = Random(0x2545_F491_4F6C_DD1D ^ (seed as u64 + 1));
        let mut arrangement = Arrangement::new(GridSize::new(columns, rows).unwrap());
        // The terminals that the commands opened and did not close, and the minimized bar,
        // kept apart from the arrangement so the test can compare the two.
        let mut open: BTreeSet<TerminalId> = BTreeSet::new();
        let mut minimized: Vec<TerminalId> = Vec::new();
        let mut used: BTreeSet<TerminalId> = BTreeSet::new();
        for step in 0..steps {
            let ids = on_grid(&arrangement);
            let picked = random.pick(&ids);
            let direction = random.pick(&directions).unwrap();
            let operation = random.below(14);
            let changed = match (operation, picked) {
                (0, _) => match arrangement.split(random.pick(&splits).unwrap()) {
                    Ok((changed, id)) => {
                        assert!(used.insert(id), "{id:?} was used before");
                        open.insert(id);
                        assert_eq!(changed.focused(), Some(id));
                        Some(changed)
                    }
                    Err(_) => None,
                },
                // A close the user asks for, or the shell of the terminal exiting.
                (1 | 13, _) => {
                    let id = if random.below(2) == 0 {
                        picked
                    } else {
                        random.pick(&minimized)
                    };
                    let id = id.unwrap_or(TerminalId(u64::MAX));
                    let close = if operation == 1 {
                        Arrangement::close
                    } else {
                        Arrangement::exit
                    };
                    let closed = close(&arrangement, id);
                    assert_eq!(closed.is_some(), open.remove(&id));
                    minimized.retain(|minimized| *minimized != id);
                    if let (13, Some(closed)) = (operation, &closed) {
                        let kept = arrangement.zoomed().filter(|zoomed| *zoomed != id);
                        assert_eq!(closed.zoomed(), kept, "an exit of {id:?} at step {step}");
                    }
                    closed
                }
                (2, Some(id)) => {
                    let changed = arrangement.minimize(id, None);
                    assert!(changed.is_some());
                    minimized.push(id);
                    changed
                }
                (3, _) if !minimized.is_empty() => {
                    let id = minimized[random.below(minimized.len())];
                    let restored = arrangement.restore(id, CellShape::SQUARE).ok();
                    if let Some(restored) = &restored {
                        minimized.retain(|minimized| *minimized != id);
                        assert_eq!(restored.focused(), Some(id));
                    }
                    restored
                }
                (4, _) => {
                    let id = if random.below(4) == 0 {
                        TerminalId(u64::MAX)
                    } else {
                        picked.unwrap_or(TerminalId(u64::MAX))
                    };
                    let focused = arrangement.focus(id);
                    assert_eq!(focused.is_some(), ids.contains(&id));
                    if let Some(focused) = &focused {
                        assert_eq!(focused.focused(), Some(id));
                    }
                    focused
                }
                (5, _) => arrangement.focus_towards(direction),
                (6, _) => {
                    let swapped = arrangement.swap_towards(direction).ok();
                    if let Some(swapped) = &swapped {
                        assert_eq!(swapped.focused(), arrangement.focused());
                    }
                    swapped
                }
                (7, _) => arrangement.resize(direction).ok(),
                (8, Some(id)) => {
                    let length = match direction {
                        Direction::Left | Direction::Right => columns,
                        Direction::Up | Direction::Down => rows,
                    };
                    let line = random.below(usize::from(length) + 1) as u16;
                    let old = arrangement.grid().rect(id).unwrap().edge(direction);
                    let moved = arrangement.move_edge_to(id, direction, line);
                    if let Some(moved) = &moved {
                        let new = moved.grid().rect(id).unwrap().edge(direction);
                        assert!(
                            new.abs_diff(line) < old.abs_diff(line),
                            "the edge went from {old} to {new} on a drag to {line}"
                        );
                    }
                    moved
                }
                (9, Some(a)) => arrangement.swap(a, random.pick(&ids).unwrap()).ok(),
                (10, _) => Some(arrangement.distribute_evenly()),
                (11, _) => {
                    let size = GridSize::new(
                        (columns as usize + random.below(9) - 4) as u16,
                        (rows as usize + random.below(5) - 2) as u16,
                    );
                    let resized = size.and_then(|size| arrangement.set_grid_size(size).ok());
                    if let Some(resized) = &resized {
                        assert_eq!(Some(resized.grid().size()), size);
                    }
                    resized
                }
                (12, _) => arrangement.toggle_zoom(),
                _ => None,
            };
            let context = format!("operation {operation} at step {step} of grid {seed}");
            if let Some(changed) = changed {
                // A focus on the zoomed terminal, a new grid size, the zoom itself and the exit
                // of another terminal's shell are the only changes that may keep a zoom
                // (`docs/design.md`, Grid and terminals).
                if !matches!(operation, 4 | 11 | 12 | 13) {
                    assert_eq!(changed.zoomed(), None, "a zoom stayed after {context}");
                }
                arrangement = changed;
            }
            assert_eq!(arrangement.minimized(), minimized, "after {context}");
            let expected: BTreeSet<TerminalId> = open
                .iter()
                .filter(|id| !minimized.contains(id))
                .copied()
                .collect();
            check_rules(arrangement.grid(), &expected, &context);
            match arrangement.focused() {
                Some(id) => assert!(
                    expected.contains(&id),
                    "{id:?} has the focus after {context}"
                ),
                None => assert!(
                    expected.is_empty(),
                    "no terminal has the focus after {context}"
                ),
            }
            let shown = arrangement.shown().count();
            match arrangement.zoomed() {
                Some(id) => {
                    assert_eq!(arrangement.focused(), Some(id), "after {context}");
                    assert_eq!(shown, 1, "the zoom shows one terminal after {context}");
                }
                None => assert_eq!(shown, expected.len(), "after {context}"),
            }
        }
    }
}

mod titles;
mod zoom;

#[test]
fn a_reopened_terminal_takes_its_rectangle_back_from_the_terminals_that_grew_into_it() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let old = arrangement.rect_of(second).unwrap();
    let arrangement = arrangement.close(second).unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 24, 12)));

    let (arrangement, reopened) = arrangement
        .reopen(old, GridSize::new(24, 12).unwrap(), CellShape::SQUARE)
        .unwrap();
    assert_ne!(reopened, second);
    assert_eq!(arrangement.grid().rect(reopened), Some(rect(12, 0, 12, 12)));
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 12, 12)));
    assert_eq!(arrangement.focused(), Some(reopened));
}

#[test]
fn a_reopened_terminal_that_cant_take_its_rectangle_back_is_placed_as_a_new_terminal() {
    // The rectangle of the closed terminal would leave the terminal under it 1 row high.
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, _) = arrangement
        .reopen(
            rect(0, 0, 24, 11),
            GridSize::new(24, 12).unwrap(),
            CellShape::SQUARE,
        )
        .unwrap();
    assert_eq!(arrangement.grid().rect(first), Some(rect(0, 0, 12, 12)));
}

#[test]
fn a_reopened_terminal_takes_the_same_share_of_a_grid_of_another_size() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, reopened) = arrangement
        .reopen(
            rect(6, 0, 6, 6),
            GridSize::new(12, 6).unwrap(),
            CellShape::SQUARE,
        )
        .unwrap();
    assert_eq!(arrangement.grid().rect(reopened), Some(rect(12, 0, 12, 12)));
}

#[test]
fn a_reopen_ends_the_zoom() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.toggle_zoom().unwrap();
    let (arrangement, _) = arrangement
        .reopen(
            rect(12, 0, 12, 12),
            GridSize::new(24, 12).unwrap(),
            CellShape::SQUARE,
        )
        .unwrap();
    assert_eq!(arrangement.zoomed(), None);
}

#[test]
fn the_rectangle_of_a_minimized_terminal_is_the_one_it_covered() {
    let (arrangement, _) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.minimize(second, None).unwrap();
    assert_eq!(arrangement.rect_of(second), Some(rect(12, 0, 12, 12)));
}
