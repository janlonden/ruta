use super::*;

/// Sizes with round numbers: a gap of 20 between items, 24 of padding around the middle,
/// nothing before the first pill, 16 between two pills and 6 after the last, nothing at the end
/// without a pill, a folder that keeps 90, a branch that keeps 120, no window buttons and no
/// sidebar.
fn sizes(room: f32) -> Sizes {
    Sizes {
        room,
        over_sidebar: None,
        window_buttons: 0.,
        folder_floor: 90.,
        branch_floor: 120.,
        gap: 20.,
        middle_padding: 24.,
        pill_gap: 16.,
        pills_start: 0.,
        pills_end: 6.,
        text_end: 0.,
    }
}

/// A folder of 300, a branch of 400 and a "Commands" label of 60 whose key adds 36. The middle
/// wants 860, and 370 with the folder and the branch at their floors.
fn wanted() -> Wanted {
    Wanted {
        folder: Some(300.),
        branch: Some(400.),
        commands: 60.,
        commands_key: 36.,
        update: None,
        claude_notifications: None,
    }
}

#[test]
fn a_wide_toolbar_shows_everything() {
    assert_eq!(
        fit(&wanted(), &sizes(2000.)),
        Fit {
            folder: Some(300.),
            branch: Some(400.),
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_branch_truncates_first() {
    // The room of 718 is 142 less than the middle wants, and the branch gives it up.
    assert_eq!(
        fit(&wanted(), &sizes(718.)),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_folder_truncates_once_the_branch_is_at_its_floor() {
    // The room of 518 is 342 less than the middle wants. The branch gives up 280 and keeps its
    // floor of 120, and the folder gives up 62.
    assert_eq!(
        fit(&wanted(), &sizes(518.)),
        Fit {
            folder: Some(238.),
            branch: Some(120.),
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_window_buttons_take_their_width_before_the_other_items() {
    // Buttons of 138 leave the other items 718 of the 856, which gives the toolbar of
    // `the_branch_truncates_first`.
    let sizes = Sizes {
        window_buttons: 138.,
        ..sizes(856.)
    };
    assert_eq!(
        fit(&wanted(), &sizes),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_middle_takes_the_room_over_the_sidebar_once_the_folder_and_the_branch_are_at_their_floors() {
    // At its floors the middle takes 370, so in 338 right of the sidebar it reaches 32 over
    // the sidebar.
    let over = |over_sidebar| {
        fit(
            &wanted(),
            &Sizes {
                over_sidebar: Some(over_sidebar),
                ..sizes(338.)
            },
        )
    };
    assert_eq!(
        over(100.),
        Fit {
            folder: Some(90.),
            branch: Some(120.),
            commands: Commands::WithKey,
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
            update: None,
            claude_notifications: None,
            over_sidebar: Some(30.),
        }
    );
}

#[test]
fn the_branch_hides_once_the_folder_and_the_branch_at_their_floors_dont_fit() {
    // The room of 338 is less than the 370 of the floors. Without the branch the middle wants
    // 440, and the folder gives up the 102 beyond 338.
    assert_eq!(
        fit(&wanted(), &sizes(338.)),
        Fit {
            folder: Some(198.),
            branch: None,
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_folder_hides_after_the_branch() {
    // The room of 188 is less than the 230 the middle takes with the folder at its floor.
    assert_eq!(
        fit(&wanted(), &sizes(188.)),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::WithKey,
            update: None,
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn without_a_pill_the_end_takes_its_space() {
    // The middle wants 860, and the end without a pill takes 6.
    let sizes = |room| Sizes {
        text_end: 6.,
        ..sizes(room)
    };
    assert_eq!(fit(&wanted(), &sizes(866.)).branch, Some(400.));
    assert_eq!(fit(&wanted(), &sizes(865.)).branch, Some(399.));
}

#[test]
fn the_commands_label_drops_its_key_and_then_hides() {
    let commands = |room| fit(&wanted(), &sizes(room)).commands;
    // The middle takes 120 with the key and 84 without it.
    assert_eq!(commands(120.), Commands::WithKey);
    assert_eq!(commands(119.), Commands::WithoutKey);
    assert_eq!(commands(84.), Commands::WithoutKey);
    assert_eq!(commands(83.), Commands::Hidden);
    assert_eq!(commands(20.), Commands::Hidden);
}

/// The items of `wanted` with an Update, whose pill is 94 wide with its label and 24 as an
/// icon. With the 6 after it, it takes 100 and 30.
fn with_update() -> Wanted {
    Wanted {
        update: Some(PillWidths {
            label: 94.,
            icon: 24.,
        }),
        ..wanted()
    }
}

#[test]
fn the_update_pill_takes_its_width_before_the_other_items() {
    // The pill's 100 leaves the other items 718 of the 818, which gives the toolbar of
    // `the_branch_truncates_first`.
    assert_eq!(
        fit(&with_update(), &sizes(818.)),
        Fit {
            folder: Some(300.),
            branch: Some(258.),
            commands: Commands::WithKey,
            update: Some(Pill::Label),
            claude_notifications: None,
            over_sidebar: None,
        }
    );
}

#[test]
fn the_update_pill_drops_its_label_once_everything_else_hides() {
    let fit = |room| fit(&with_update(), &sizes(room));
    // The "Commands" label without its key takes 84 and the pill 100.
    assert_eq!(fit(184.).commands, Commands::WithoutKey);
    assert_eq!(fit(184.).update, Some(Pill::Label));
    // The empty middle takes 24.
    assert_eq!(fit(183.).commands, Commands::Hidden);
    assert_eq!(fit(124.).update, Some(Pill::Label));
    // The icon's 30 would leave room for the "Commands" label, which stays hidden.
    assert_eq!(
        fit(123.),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::Hidden,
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
    // The empty middle takes 24, the update pill 94, the notifications pill 114, the 16
    // between the pills and the 6 after them.
    assert_eq!(fit(254.).commands, Commands::Hidden);
    assert_eq!(fit(254.).claude_notifications, Some(Pill::Label));
    // The notifications pill's icon gives back 90, which the "Commands" label doesn't get.
    assert_eq!(
        fit(253.),
        Fit {
            folder: None,
            branch: None,
            commands: Commands::Hidden,
            update: Some(Pill::Label),
            claude_notifications: Some(Pill::Icon),
            over_sidebar: None,
        }
    );
    // The notifications pill's icon takes 24 and the 16 before it.
    assert_eq!(fit(164.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(163.).claude_notifications, None);
    assert_eq!(fit(163.).update, Some(Pill::Label));
    assert_eq!(fit(124.).update, Some(Pill::Label));
    assert_eq!(fit(123.).update, Some(Pill::Icon));
    assert_eq!(fit(123.).claude_notifications, None);
    assert_eq!(fit(20.).update, Some(Pill::Icon));
}

#[test]
fn the_notifications_pill_alone_drops_its_label_once_everything_else_hides() {
    let wanted = Wanted {
        update: None,
        ..with_both_pills()
    };
    let fit = |room| fit(&wanted, &sizes(room));
    assert_eq!(fit(144.).claude_notifications, Some(Pill::Label));
    assert_eq!(fit(144.).update, None);
    assert_eq!(fit(143.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(54.).claude_notifications, Some(Pill::Icon));
    assert_eq!(fit(53.).claude_notifications, None);
}

#[test]
fn without_an_update_the_toolbar_has_no_pill() {
    assert_eq!(fit(&wanted(), &sizes(2000.)).update, None);
}

#[test]
fn the_items_never_take_more_than_the_room_until_everything_hides() {
    for wanted in [wanted(), with_update(), with_both_pills()] {
        for window_buttons in [0., 138.] {
            for room in (0..2400).step_by(7).map(|room| room as f32) {
                let sizes = Sizes {
                    window_buttons,
                    pills_start: 10.,
                    text_end: 6.,
                    ..sizes(room)
                };
                let fit = fit(&wanted, &sizes);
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
                    && fit.update != Some(Pill::Label)
                    && fit.claude_notifications.is_none();
                assert!(
                    middle + pill + window_buttons <= room || everything_hidden,
                    "{middle} + {pill} + {window_buttons} passes {room}: {fit:?}"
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
