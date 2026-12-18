use super::*;

/// The window's width in `sizes`.
const WINDOW: f32 = 1100.;

/// Sizes with round numbers in a window `WINDOW` wide with the sidebar 260 wide: the grid from
/// 260 to 1092, the sidebar button ending at 116, the buttons ending 8 from the window's right
/// edge, a field of 400 at most, 8 to a neighbour and between buttons, a folder that keeps 90, a
/// branch that keeps 120, icons of 16, 8 between the field's parts, 12 of padding and the key 5
/// from the field's end.
fn sizes() -> Sizes {
    Sizes {
        grid_middle: (260. + WINDOW - 8.) / 2.,
        sidebar_button_end: 116.,
        buttons_end: WINDOW - 8.,
        field_width: 400.,
        spacing: 8.,
        folder_floor: 90.,
        branch_floor: 120.,
        icon: 16.,
        gap: 8.,
        padding: 12.,
        key_inset: 5.,
    }
}

/// `sizes` in a window `width` wide, with the sidebar 260 wide or hidden.
fn sizes_at(width: f32, sidebar: bool) -> Sizes {
    let grid_left = if sidebar { 260. } else { 8. };
    Sizes {
        grid_middle: (grid_left + width - 8.) / 2.,
        buttons_end: width - 8.,
        ..sizes()
    }
}

/// A folder of 100, a branch of 120 and a key of 40. With the key, the field wants 16 + 8 +
/// 100 + 8 + 16 + 8 + 120 = 276 for the folder and the branch, and 53 at each side for the key.
fn wanted() -> Wanted {
    Wanted {
        folder: Some(100.),
        branch: Some(120.),
        key: Some(40.),
        update: None,
        notifications: None,
    }
}

/// `wanted` with an Update button of 110 with its label and 28 with its icon alone, and the
/// Notifications button of 28.
fn with_buttons() -> Wanted {
    Wanted {
        update: Some(ButtonWidths {
            label: 110.,
            icon: 28.,
        }),
        notifications: Some(28.),
        ..wanted()
    }
}

/// Where the buttons at the right end start in a window `width` wide, from the widths of
/// `with_buttons`, or where the toolbar's right end is without them.
fn buttons_start(width: f32, wanted: &Wanted, update: Option<ButtonForm>) -> f32 {
    let update = update.map(|form| match form {
        ButtonForm::Label => 110.,
        ButtonForm::Icon => 28.,
    });
    let notifications = wanted.notifications.map(|_| 28.);
    let buttons: Vec<f32> = [update, notifications].into_iter().flatten().collect();
    width - 8. - buttons.iter().sum::<f32>() - 8. * buttons.len().saturating_sub(1) as f32
}

/// Each window width from 400 to 2400.
fn widths() -> impl DoubleEndedIterator<Item = f32> {
    (400_u16..=2400).step_by(3).map(f32::from)
}

#[test]
fn a_wide_toolbar_shows_the_whole_field_with_its_key_and_the_update_button_with_its_label() {
    assert_eq!(
        fit(&with_buttons(), &sizes()),
        Fit {
            field: Some(Field {
                left: 676. - 200.,
                width: 400.,
                folder: Some(100.),
                branch: Some(120.),
                key: true,
            }),
            update: Some(ButtonForm::Label),
            notifications: true,
        }
    );
}

#[test]
fn the_fields_middle_stays_on_the_grids_middle_at_every_width() {
    for wanted in [wanted(), with_buttons()] {
        for sidebar in [true, false] {
            for width in widths() {
                let sizes = sizes_at(width, sidebar);
                let Some(field) = fit(&wanted, &sizes).field else {
                    continue;
                };
                assert!(
                    (field.left + field.width / 2. - sizes.grid_middle).abs() < 0.01,
                    "at {width}: {field:?}"
                );
            }
        }
    }
}

#[test]
fn the_field_never_comes_within_8_of_the_sidebar_button_or_the_buttons_at_the_right() {
    for wanted in [wanted(), with_buttons()] {
        for sidebar in [true, false] {
            for width in widths() {
                let fit = fit(&wanted, &sizes_at(width, sidebar));
                let Some(field) = fit.field else {
                    continue;
                };
                assert!(field.left >= 116. + 8. - 0.01, "at {width}: {fit:?}");
                let end = buttons_start(width, &wanted, fit.update);
                let room = if end < width - 8. { end - 8. } else { end };
                assert!(
                    field.left + field.width <= room + 0.01,
                    "at {width}: {fit:?}"
                );
            }
        }
    }
}

#[test]
fn the_field_is_400_wide_while_it_has_the_room() {
    for width in widths() {
        let sizes = sizes_at(width, true);
        let field = fit(&with_buttons(), &sizes).field;
        let room =
            (sizes.grid_middle - 124.).min(width - 8. - 28. - 8. - 110. - 8. - sizes.grid_middle);
        if room >= 200. {
            assert_eq!(field.map(|field| field.width), Some(400.), "at {width}");
        } else {
            assert!(
                field.is_none_or(|field| field.width < 400.),
                "at {width}: {field:?}"
            );
        }
    }
}

/// How much the field and the buttons give up, from nothing to the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum GivenUp {
    Nothing,
    Key,
    Branch,
    FolderToItsFloor,
    UpdateLabel,
}

/// What `fit` has given up, with the folder and the branch of `wanted()`.
fn given_up(fit: &Fit, sizes: &Sizes) -> GivenUp {
    if fit.update == Some(ButtonForm::Icon) {
        // The room that the icon gives back brings back nothing that hid before, and the
        // folder keeps its floor.
        assert!(
            fit.field.is_none_or(|field| !field.key
                && field.branch.is_none()
                && field
                    .folder
                    .is_some_and(|folder| folder >= sizes.folder_floor)),
            "{fit:?}"
        );
        return GivenUp::UpdateLabel;
    }
    let field = fit
        .field
        .expect("the field shows while the Update button has its label");
    match (field.key, field.branch, field.folder) {
        (true, Some(_), Some(_)) => GivenUp::Nothing,
        (false, Some(_), Some(_)) => GivenUp::Key,
        (false, None, Some(folder)) if folder >= 100. => GivenUp::Branch,
        (false, None, Some(folder)) => {
            assert!(folder >= sizes.folder_floor, "{fit:?}");
            GivenUp::FolderToItsFloor
        }
        _ => panic!("the field gives up its parts in another order: {fit:?}"),
    }
}

#[test]
fn the_field_gives_up_its_key_then_its_branch_then_the_folder_down_to_its_floor_and_then_the_update_button_its_label()
 {
    for sidebar in [true, false] {
        let seen: Vec<GivenUp> = widths()
            .rev()
            .map(|width| {
                let sizes = sizes_at(width, sidebar);
                given_up(&fit(&with_buttons(), &sizes), &sizes)
            })
            .collect();
        assert!(
            seen.is_sorted(),
            "with the sidebar {sidebar}, the toolbar gives back what it gave up: {seen:?}"
        );
        let mut steps = seen.clone();
        steps.dedup();
        assert_eq!(
            steps,
            [
                GivenUp::Nothing,
                GivenUp::Key,
                GivenUp::Branch,
                GivenUp::FolderToItsFloor,
                GivenUp::UpdateLabel
            ],
            "with the sidebar {sidebar}"
        );
    }
}

#[test]
fn the_branch_and_then_the_folder_shorten_to_their_floors_before_the_key_goes() {
    let long = Wanted {
        folder: Some(200.),
        branch: Some(300.),
        ..with_buttons()
    };
    let field = fit(&long, &sizes()).field.unwrap();
    // 400 less 53 at each side less the icons and the gaps leaves 238 of text.
    assert_eq!(
        (field.key, field.folder, field.branch),
        (true, Some(118.), Some(120.))
    );
}

#[test]
fn what_the_field_shows_fits_in_it() {
    for wanted in [wanted(), with_buttons()] {
        for sidebar in [true, false] {
            for width in widths() {
                let sizes = sizes_at(width, sidebar);
                let fit = fit(&wanted, &sizes);
                let Some(field) = fit.field else {
                    continue;
                };
                let parts: Vec<f32> = [field.folder, field.branch]
                    .into_iter()
                    .flatten()
                    .map(|text| 16. + 8. + text)
                    .collect();
                let content = parts.iter().sum::<f32>() + 8. * parts.len().saturating_sub(1) as f32;
                let side = if field.key { 5. + 40. + 8. } else { 12. };
                if fit.update == Some(ButtonForm::Label) {
                    assert!(
                        content + 2. * side <= field.width + 0.01,
                        "at {width}: {fit:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_field_hides_rather_than_show_without_its_folder() {
    for wanted in [wanted(), with_buttons()] {
        for sidebar in [true, false] {
            for width in widths() {
                let fit = fit(&wanted, &sizes_at(width, sidebar));
                assert!(
                    fit.field.is_none_or(|field| field.folder.is_some()),
                    "at {width}: {fit:?}"
                );
            }
        }
    }
}

/// The buttons at the right end at font size 48 on Windows: a control of 112 for the Update
/// button's icon and for the Notifications button, and the window buttons of 138 after them.
/// The sidebar button ends at 72.
fn large(width: f32, sidebar: bool) -> (Wanted, Sizes) {
    let wanted = Wanted {
        update: Some(ButtonWidths {
            label: 440.,
            icon: 112.,
        }),
        notifications: Some(112.),
        ..wanted()
    };
    let sizes = Sizes {
        sidebar_button_end: 72.,
        buttons_end: width - 138. - 8.,
        ..sizes_at(width, sidebar)
    };
    (wanted, sizes)
}

#[test]
fn the_buttons_at_the_right_never_come_within_8_of_the_sidebar_button() {
    for sidebar in [true, false] {
        for width in widths() {
            let (wanted, sizes) = large(width, sidebar);
            let fit = fit(&wanted, &sizes);
            let update = wanted
                .update
                .zip(fit.update)
                .map(|(widths, form)| match form {
                    ButtonForm::Label => widths.label,
                    ButtonForm::Icon => widths.icon,
                });
            let notifications = wanted.notifications.filter(|_| fit.notifications);
            let shown: Vec<f32> = [notifications, update].into_iter().flatten().collect();
            let start = sizes.buttons_end
                - shown.iter().sum::<f32>()
                - 8. * shown.len().saturating_sub(1) as f32;
            assert!(start >= 72. + 8. - 0.01, "at {width}: {fit:?}");
        }
    }
}

#[test]
fn the_notifications_button_hides_before_the_update_button_and_after_the_field() {
    let mut hid = false;
    for width in widths().rev() {
        let (wanted, sizes) = large(width, false);
        let fit = fit(&wanted, &sizes);
        if !fit.notifications {
            hid = true;
            assert_eq!(fit.field, None, "at {width}: {fit:?}");
        }
        assert!(
            fit.update.is_some() || !fit.notifications,
            "at {width}: {fit:?}"
        );
    }
    assert!(hid, "the Notifications button never hides");
}

#[test]
fn the_toolbar_shows_the_notifications_button_while_it_has_the_room() {
    assert!(fit(&with_buttons(), &sizes()).notifications);
    assert!(!fit(&wanted(), &sizes()).notifications);
}

#[test]
fn without_an_update_the_toolbar_has_no_update_button() {
    assert_eq!(fit(&wanted(), &sizes()).update, None);
}

#[test]
fn a_field_without_a_folder_shows_its_key() {
    let wanted = Wanted {
        folder: None,
        branch: None,
        ..with_buttons()
    };
    let field = fit(&wanted, &sizes()).field.unwrap();
    assert_eq!((field.key, field.folder, field.branch), (true, None, None));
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

#[test]
fn the_palettes_box_keeps_its_middle_on_the_grids_and_narrows_before_it_nears_an_edge() {
    let wide = PaletteRoom {
        grid_middle: 676.,
        left_end: 0.,
        right_end: WINDOW,
        spacing: 8.,
    }
    .palette_box(580.);
    assert_eq!(
        wide,
        Across {
            left: 386.,
            width: 580.
        }
    );
    let near_the_right = PaletteRoom {
        grid_middle: 800.,
        left_end: 0.,
        right_end: 1000.,
        spacing: 8.,
    }
    .palette_box(580.);
    assert_eq!(
        near_the_right,
        Across {
            left: 608.,
            width: 384.
        }
    );
    let near_the_left = PaletteRoom {
        grid_middle: 200.,
        left_end: 0.,
        right_end: 1000.,
        spacing: 8.,
    }
    .palette_box(580.);
    assert_eq!(
        near_the_left,
        Across {
            left: 8.,
            width: 384.
        }
    );
}

#[test]
fn the_palettes_box_keeps_the_spacing_from_the_window_buttons_at_the_left_end() {
    // macOS draws the window buttons up to 76 pixels from the left edge.
    let narrow = PaletteRoom {
        grid_middle: 300.,
        left_end: 76.,
        right_end: 600.,
        spacing: 8.,
    }
    .palette_box(580.);
    assert_eq!(
        narrow,
        Across {
            left: 84.,
            width: 432.
        }
    );
}
