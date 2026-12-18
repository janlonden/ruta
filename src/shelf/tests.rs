use super::*;
use crate::grid::TerminalId;

/// Entries of 100 with a gap of 8 and a "+N" entry of 40.
const GAP: f32 = 8.;
const MORE: f32 = 40.;

#[test]
fn every_entry_shows_while_they_all_fit_without_the_more_entry() {
    // Three entries take 316.
    assert_eq!(shown_entries(&[100.; 3], MORE, GAP, 316.), 3);
    assert_eq!(shown_entries(&[], MORE, GAP, 0.), 0);
}

#[test]
fn entries_that_dont_all_fit_leave_room_for_the_more_entry() {
    // Two entries and "+N" take 256, and three entries and "+N" 364.
    assert_eq!(shown_entries(&[100.; 4], MORE, GAP, 315.), 2);
    assert_eq!(shown_entries(&[100.; 4], MORE, GAP, 256.), 2);
    assert_eq!(shown_entries(&[100.; 4], MORE, GAP, 255.), 1);
}

#[test]
fn a_shelf_too_narrow_for_one_entry_beside_the_more_entry_shows_the_more_entry_alone() {
    assert_eq!(shown_entries(&[100.; 4], MORE, GAP, 147.), 0);
    assert_eq!(shown_entries(&[100.], MORE, GAP, 99.), 0);
}

/// A minimized terminal with id `id` and `mark`.
fn minimized(id: u64, mark: Mark) -> MinimizedTerminal {
    MinimizedTerminal {
        id: TerminalId(id),
        title: format!("sh {id}"),
        mark,
    }
}

#[test]
fn a_terminal_minimized_into_a_full_shelf_raises_the_more_entrys_count_and_brings_its_mark() {
    let mut terminals: Vec<MinimizedTerminal> = [Mark::Idle, Mark::Running, Mark::Idle, Mark::Idle]
        .into_iter()
        .zip(1..)
        .map(|(mark, id)| minimized(id, mark))
        .collect();
    // The room of 150 holds one entry of 100 and "+N".
    let shown = shown_entries(&[100.; 4], MORE, GAP, 150.);
    assert_eq!(
        more(&terminals[shown..]),
        Some(More {
            count: 3,
            mark: Mark::Running
        })
    );

    terminals.push(minimized(5, Mark::Attention));
    let shown = shown_entries(&[100.; 5], MORE, GAP, 150.);
    assert_eq!(shown, 1);
    assert_eq!(
        more(&terminals[shown..]),
        Some(More {
            count: 4,
            mark: Mark::Attention
        })
    );
}

#[test]
fn the_more_entry_shows_attention_then_failed_then_finished_then_running_then_idle() {
    let mark = |marks: &[Mark]| {
        let terminals: Vec<MinimizedTerminal> = marks
            .iter()
            .zip(1..)
            .map(|(&mark, id)| minimized(id, mark))
            .collect();
        more(&terminals).map(|more| more.mark)
    };
    assert_eq!(mark(&[Mark::Idle, Mark::Idle]), Some(Mark::Idle));
    assert_eq!(mark(&[Mark::Idle, Mark::Running]), Some(Mark::Running));
    let failed = Mark::Ended(Ending::Failed);
    let finished = Mark::Ended(Ending::Finished);
    assert_eq!(mark(&[Mark::Running, finished, Mark::Idle]), Some(finished));
    // Among ended terminals the cross of a failed command comes before the check.
    assert_eq!(mark(&[finished, failed, finished]), Some(failed));
    assert_eq!(
        mark(&[failed, Mark::Attention, Mark::Running]),
        Some(Mark::Attention)
    );
    assert_eq!(mark(&[]), None);
}
