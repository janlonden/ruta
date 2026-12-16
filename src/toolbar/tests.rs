use super::*;
use crate::grid::TerminalId;

/// Sizes with round numbers: a gap of 20 between items, 24 of padding around the middle and
/// 32 around the minimized bar, nothing before the first pill, 16 between two pills and 6
/// after the last, nothing at the end without a pill, a folder that keeps 90, a branch that
/// keeps 120, no window buttons and no sidebar.
fn sizes(room: f32) -> Sizes {
    Sizes {
        room,
        over_sidebar: None,
        window_buttons: 0.,
        folder_floor: 90.,
        branch_floor: 120.,
        gap: 20.,
        middle_padding: 24.,
        bar_padding: 32.,
        pill_gap: 16.,
        pills_start: 0.,
        pills_end: 6.,
        text_end: 0.,
        bar_max_width: 0.5,
    }
}

/// A folder of 300, a branch of 400, a "Commands" label of 60 whose key adds 36, four
/// minimized entries of 300 and a "+N" entry of 30. The middle wants 860 and the whole bar
/// 1292.
fn wanted() -> Wanted {
    Wanted {
        folder: Some(300.),
        branch: Some(400.),
        commands: 60.,
        commands_key: 36.,
        entries: vec![300.; 4],
        more: 30.,
        update: None,
        claude_notifications: None,
    }
}

#[test]
fn a_wide_toolbar_shows_everything_but_the_entries_past_the_bars_cap() {
    // The cap is 1000. Two entries and "+N" take 702, and a third would make 1022.
    assert_eq!(
        fit(&wanted(), &sizes(2000.)),
        Fit {
            folder: Some(300.),
            branch: Some(400.),
            commands: Commands::WithKey,
            shown_entries: 2,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_branch_truncates_once_the_bar_is_at_its_cap() {
    // The cap is 550, which holds one entry and "+N" in 382. That leaves the middle 718 of
    // the 860 it wants, and the branch gives up the 142.
    assert_eq!(
        fit(&wanted(), &sizes(1100.)),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            shown_entries: 1,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_folder_truncates_once_the_branch_is_at_its_floor() {
    // The cap of 450 still holds one entry and "+N" in 382, which leaves the middle 518. The
    // branch gives up 280 of the 342 and keeps its floor of 120, and the folder gives up 62.
    assert_eq!(
        fit(&wanted(), &sizes(900.)),
        Fit {
            folder: Some(238.),
            branch: Some(120.),
            commands: Commands::WithKey,
            shown_entries: 1,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_window_buttons_take_their_width_before_the_other_items() {
    // Buttons of 138 leave the other items 1100 of the 1238, which gives the toolbar of
    // `the_branch_truncates_once_the_bar_is_at_its_cap`.
    let sizes = Sizes {
        window_buttons: 138.,
        ..sizes(1238.)
    };
    assert_eq!(
        fit(&wanted(), &sizes),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            shown_entries: 1,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_middle_takes_the_room_over_the_sidebar_once_the_folder_and_the_branch_are_at_their_floors() {
    // The bar keeps only "+N" in 62, which leaves the middle 338 right of the sidebar. At its
    // floors the middle takes 370, so it reaches 32 over the sidebar.
    let over = |over_sidebar| {
        fit(
            &wanted(),
            &Sizes {
                over_sidebar: Some(over_sidebar),
                ..sizes(400.)
            },
        )
    };
    assert_eq!(
        over(100.),
        Fit {
            folder: Some(90.),
            branch: Some(120.),
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: Some(32.),
        }
    );
    // With 30 over the sidebar the middle reaches all of it, and the branch hides. The folder
    // shortens to the 338 right of the sidebar and the 30 over it.
    assert_eq!(
        over(30.),
        Fit {
            folder: Some(228.),
            branch: None,
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: Some(30.),
        }
    );
}

#[test]
fn the_middle_reaches_all_the_way_over_the_sidebar_before_the_bar_leaves_out_an_entry() {
    // The cap of 200 holds one entry and "+N" in 182, which with the 100 over the sidebar
    // leaves the middle 318, less than the 370 of its floors. "+N" alone leaves it the 338
    // right of the sidebar and all 100 over it, and the branch and the folder give up the
    // 422 beyond that 438.
    let sizes = Sizes {
        over_sidebar: Some(100.),
        ..sizes(400.)
    };
    assert_eq!(
        fit(&short_entries(), &sizes),
        Fit {
            folder: Some(158.),
            branch: Some(120.),
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: Some(100.),
        }
    );
}

/// The items of `wanted` with entries of 100, so the bar takes 32 for its padding, 120 per
/// entry and 30 for "+N".
fn short_entries() -> Wanted {
    Wanted {
        entries: vec![100.; 4],
        ..wanted()
    }
}

#[test]
fn the_bar_drops_entries_below_its_cap_until_only_the_more_entry_is_left() {
    // The middle at its floors takes 370.
    let wanted = short_entries();
    // The cap of 325 holds two entries in 302, which leaves the middle 348. One entry
    // leaves it 468, and the branch and the folder give up the 392 beyond that.
    assert_eq!(
        fit(&wanted, &sizes(650.)),
        Fit {
            folder: Some(188.),
            branch: Some(120.),
            commands: Commands::WithKey,
            shown_entries: 1,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
    // "+N" alone takes 62 and leaves the middle 438.
    assert_eq!(
        fit(&wanted, &sizes(500.)),
        Fit {
            folder: Some(158.),
            branch: Some(120.),
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_branch_hides_once_only_the_more_entry_is_left() {
    // "+N" alone leaves the middle 338, less than the 370 of its floors. Without the branch
    // the middle wants 440, and the folder gives up the 102 beyond 338.
    assert_eq!(
        fit(&short_entries(), &sizes(400.)),
        Fit {
            folder: Some(198.),
            branch: None,
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_folder_hides_after_the_branch() {
    // "+N" alone leaves the middle 188, less than the 230 it takes with the folder at its
    // floor.
    assert_eq!(
        fit(&short_entries(), &sizes(250.)),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::WithKey,
            shown_entries: 0,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn without_a_minimized_terminal_the_bar_takes_no_room() {
    let wanted = Wanted {
        entries: Vec::new(),
        ..wanted()
    };
    // The middle wants 860, and the end without a pill takes 6.
    let sizes = |room| Sizes {
        text_end: 6.,
        ..sizes(room)
    };
    assert_eq!(fit(&wanted, &sizes(866.)).branch, Some(400.));
    assert_eq!(fit(&wanted, &sizes(865.)).branch, Some(399.));
}

#[test]
fn the_commands_label_drops_its_key_and_then_hides() {
    let commands = |room| fit(&short_entries(), &sizes(room)).commands;
    // The middle takes 120 with the key and 84 without it, and "+N" takes 62.
    assert_eq!(commands(182.), Commands::WithKey);
    assert_eq!(commands(170.), Commands::WithoutKey);
    assert_eq!(commands(146.), Commands::WithoutKey);
    assert_eq!(commands(140.), Commands::Hidden);
    assert_eq!(commands(20.), Commands::Hidden);
}

/// The items of `short_entries` with an Update, whose pill is 94 wide with its label and 24
/// as an icon. With the 6 after it, it takes 100 and 30.
fn with_update() -> Wanted {
    Wanted {
        update: Some(PillWidths {
            label: 94.,
            icon: 24.,
        }),
        ..short_entries()
    }
}

#[test]
fn the_update_pill_takes_its_width_before_the_other_items() {
    // The pill's 100 leaves the other items 1100 of the 1200, which gives the toolbar of
    // `the_branch_truncates_once_the_bar_is_at_its_cap`.
    let wanted = Wanted {
        entries: vec![300.; 4],
        ..with_update()
    };
    assert_eq!(
        fit(&wanted, &sizes(1200.)),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            shown_entries: 1,
            update: Some(Pill::Label),
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_update_pill_drops_its_label_once_everything_else_but_the_more_entry_hides() {
    let fit = |room| fit(&with_update(), &sizes(room));
    // The "Commands" label without its key takes 84, "+N" 62 and the pill 100.
    assert_eq!(fit(246.).commands, Commands::WithoutKey);
    assert_eq!(fit(246.).update, Some(Pill::Label));
    // The empty middle takes 24.
    assert_eq!(fit(240.).commands, Commands::Hidden);
    assert_eq!(fit(186.).update, Some(Pill::Label));
    // The icon's 30 would leave room for the "Commands" label, which stays hidden.
    assert_eq!(
        fit(185.),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::Hidden,
            shown_entries: 0,
            update: Some(Pill::Icon),
            claude_notifications: None,
            over_sidebar: None,
        }
    );
    assert_eq!(fit(20.).update, Some(Pill::Icon));
}

/// The items of `with_update` with the notifications pill, which is 114 wide with its label and
/// 24 as an icon. Alone, with the 6 after it, it takes 120 and 30. After the update pill it
/// takes 16 more.
fn with_both_pills() -> Wanted {
    Wanted {
        claude_notifications: Some(PillWidths {
            label: 114.,
            icon: 24.,
        }),
        ..with_update()
    }
}

#[test]
fn the_notifications_pill_drops_its_label_and_hides_before_the_update_pill_drops_its_label() {
    let fit = |room| fit(&with_both_pills(), &sizes(room));
    // The empty middle takes 24, "+N" 62, the update pill 94, the notifications pill 114,
    // the 16 between the pills and the 6 after them.
    assert_eq!(fit(316.).commands, Commands::Hidden);
    assert_eq!(fit(316.).claude_notifications, Some(Pill::Label));
    // The notifications pill's icon gives back 90, which the "Commands" label doesn't get.
    assert_eq!(
        fit(315.),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::Hidden,
            shown_entries: 0,
            update: Some(Pill::Label),
            claude_notifications: Some(Pill::Icon),
            over_sidebar: None,
        }
    );
    // The notifications pill's icon takes 24 and the 16 before it.
    assert_eq!(fit(226.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(225.).claude_notifications, None);
    assert_eq!(fit(225.).update, Some(Pill::Label));
    assert_eq!(fit(186.).update, Some(Pill::Label));
    assert_eq!(fit(185.).update, Some(Pill::Icon));
    assert_eq!(fit(185.).claude_notifications, None);
    assert_eq!(fit(20.).update, Some(Pill::Icon));
}

#[test]
fn the_notifications_pill_alone_drops_its_label_once_everything_else_but_the_more_entry_hides() {
    let wanted = Wanted {
        update: None,
        ..with_both_pills()
    };
    let fit = |room| fit(&wanted, &sizes(room));
    assert_eq!(fit(206.).claude_notifications, Some(Pill::Label));
    assert_eq!(fit(206.).update, None);
    assert_eq!(fit(205.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(116.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(115.).claude_notifications, None);
}

#[test]
fn without_an_update_the_toolbar_has_no_pill() {
    assert_eq!(fit(&short_entries(), &sizes(2000.)).update, None);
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
fn a_terminal_minimized_into_a_full_bar_raises_the_more_entrys_count_and_brings_its_mark() {
    let mut terminals: Vec<MinimizedTerminal> = [Mark::Idle, Mark::Running, Mark::Idle, Mark::Idle]
        .into_iter()
        .zip(1..)
        .map(|(mark, id)| minimized(id, mark))
        .collect();
    // The room of 1100 holds one entry of 300 and "+N".
    let shown = fit(&wanted(), &sizes(1100.)).shown_entries;
    assert_eq!(
        more(&terminals[shown..]),
        Some(More {
            count: 3,
            mark: Mark::Running
        })
    );

    terminals.push(minimized(5, Mark::Attention));
    let wanted = Wanted {
        entries: vec![300.; 5],
        ..wanted()
    };
    let shown = fit(&wanted, &sizes(1100.)).shown_entries;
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

#[test]
fn the_items_never_take_more_than_the_room_until_everything_but_the_more_entry_hides() {
    for wanted in [wanted(), short_entries(), with_update(), with_both_pills()] {
        for window_buttons in [0., 138.] {
            for room in (0..2400).step_by(7).map(|room| room as f32) {
                let sizes = Sizes {
                    window_buttons,
                    pills_start: 10.,
                    text_end: 6.,
                    ..sizes(room)
                };
                let fit = fit(&wanted, &sizes);
                let bar = bar_width(&wanted, &sizes, fit.shown_entries);
                let commands = match fit.commands {
                    Commands::WithKey => Some(wanted.commands + wanted.commands_key),
                    Commands::WithoutKey => Some(wanted.commands),
                    Commands::Hidden => None,
                };
                let middle = middle_width([fit.folder, fit.branch, commands], &sizes);
                let width = |widths: Option<PillWidths>, pill: Option<Pill>| {
                    widths.zip(pill).map(|(widths, pill)| match pill {
                        Pill::Label => widths.label,
                        Pill::Icon => widths.icon,
                    })
                };
                let pills: Vec<f32> = [
                    width(wanted.update, fit.update),
                    width(wanted.claude_notifications, fit.claude_notifications),
                ]
                .into_iter()
                .flatten()
                .collect();
                let pill = match pills.len() {
                    0 => sizes.text_end,
                    count => {
                        sizes.pills_start
                            + pills.iter().sum::<f32>()
                            + sizes.pill_gap * (count - 1) as f32
                            + sizes.pills_end
                    }
                };
                let everything_hidden = fit.commands == Commands::Hidden
                    && fit.shown_entries == 0
                    && fit.update != Some(Pill::Label)
                    && fit.claude_notifications.is_none();
                assert!(
                    middle + bar + pill + window_buttons <= room || everything_hidden,
                    "{middle} + {bar} + {pill} + {window_buttons} passes {room}: {fit:?}"
                );
                assert!(
                    bar <= (room - window_buttons - pill) * 0.5 || fit.shown_entries == 0,
                    "{fit:?} at {room} with {window_buttons}"
                );
            }
        }
    }
}

#[test]
fn a_double_click_on_the_toolbar_maximizes_or_restores_the_window_on_linux() {
    assert_eq!(press(Platform::Linux, 2), ToolbarPress::ZoomWindow);
}

#[test]
fn a_double_click_on_the_toolbar_does_what_the_system_does_on_macos_and_windows() {
    for platform in [Platform::MacOs, Platform::Windows] {
        assert_eq!(
            press(platform, 2),
            ToolbarPress::TitleBarDoubleClick,
            "{platform:?}"
        );
    }
}

#[test]
fn a_press_on_the_toolbar_that_is_not_a_double_click_moves_the_window() {
    for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
        for click_count in [1, 3] {
            assert_eq!(
                press(platform, click_count),
                ToolbarPress::MoveWindow,
                "{platform:?} {click_count}"
            );
        }
    }
}
