use super::*;

/// The window's width in `sizes`.
const WINDOW: f32 = 1100.;

/// Sizes with round numbers in a window `WINDOW` wide: the sidebar button ending at 116, the
/// buttons ending 8 from the window's right edge, 8 to a neighbour and between buttons, a folder
/// that keeps 90, a branch that keeps 120, icons of 16, 8 between the field's parts, 12 of
/// padding and the key 5 from the field's end.
fn sizes() -> Sizes {
    Sizes {
        window: WINDOW,
        sidebar_button_end: 116.,
        buttons_end: WINDOW - 8.,
        spacing: 8.,
        folder_floor: 90.,
        branch_floor: 120.,
        icon: 16.,
        gap: 8.,
        padding: 12.,
        key_inset: 5.,
    }
}

/// `sizes` in a window `width` wide.
fn sizes_at(width: f32) -> Sizes {
    Sizes {
        window: width,
        buttons_end: width - 8.,
        ..sizes()
    }
}

/// A folder of 100, a branch of 120 and a key of 40. With the key, the field wants 16 + 8 +
/// 100 + 8 + 16 + 8 + 120 = 276 for the folder and the branch, and 53 at each side for the key:
/// `WHOLE` in all.
fn wanted() -> Wanted {
    Wanted {
        folder: Some(100.),
        branch: Some(120.),
        key: Some(40.),
        update: None,
        notifications: None,
    }
}

/// The width of the field that shows all of `wanted`.
const WHOLE: f32 = 276. + 2. * 53.;

/// The field with all of `wanted` in a window of even width: `WHOLE` and a pixel of slack,
/// rounded up to an even width.
const FIELD: f32 = WHOLE + 2.;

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

/// Each window width from 1100 down to 400.
fn narrowing() -> impl Iterator<Item = f32> {
    (400_u16..=1100).rev().map(f32::from)
}

/// Where the field may end at the latest in a window `width` wide: 8 before the buttons at the
/// right end, or at `buttons_end` without them.
fn field_end(width: f32, wanted: &Wanted, fit: &Fit) -> f32 {
    let update = wanted.update.and(fit.update);
    let notifications = wanted.notifications.filter(|_| fit.notifications);
    let end = buttons_start(
        width,
        &Wanted {
            notifications,
            ..wanted.clone()
        },
        update,
    );
    if end < width - 8. { end - 8. } else { end }
}

#[test]
fn the_fields_middle_is_the_windows_middle_and_it_keeps_8_from_each_neighbour_from_1100_down_to_400()
 {
    for wanted in [wanted(), with_buttons()] {
        assert!(fit(&wanted, &sizes_at(1100.)).field.is_some());
        for width in narrowing() {
            let fit = fit(&wanted, &sizes_at(width));
            let Some(field) = fit.field else {
                continue;
            };
            assert!(
                (field.left + field.width / 2. - width / 2.).abs() < 0.01,
                "at {width}: {fit:?}"
            );
            assert!(field.left >= 116. + 8. - 0.01, "at {width}: {fit:?}");
            assert!(
                field.left + field.width <= field_end(width, &wanted, &fit) + 0.01,
                "at {width}: {fit:?}"
            );
        }
    }
}

#[test]
fn a_wide_toolbar_shows_the_whole_field_with_its_key_and_the_update_button_with_its_label() {
    assert_eq!(
        fit(&with_buttons(), &sizes()),
        Fit {
            field: Some(Field {
                left: 550. - FIELD / 2.,
                width: FIELD,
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
fn the_field_never_comes_within_8_of_the_sidebar_button_or_the_buttons_at_the_right() {
    for wanted in [wanted(), with_buttons()] {
        for width in widths() {
            let fit = fit(&wanted, &sizes_at(width));
            let Some(field) = fit.field else {
                continue;
            };
            assert!(field.left >= 116. + 8. - 0.01, "at {width}: {fit:?}");
            assert!(
                field.left + field.width <= field_end(width, &wanted, &fit) + 0.01,
                "at {width}: {fit:?}"
            );
        }
    }
}

/// The width of what `field` shows: its folder and branch with their icons in its middle,
/// and at each side the key caps with their inset or the padding.
fn shown_width(field: &Field) -> f32 {
    let parts: Vec<f32> = [field.folder, field.branch]
        .into_iter()
        .flatten()
        .map(|text| 16. + 8. + text)
        .collect();
    let content = parts.iter().sum::<f32>() + 8. * parts.len().saturating_sub(1) as f32;
    let side = if field.key { 5. + 40. + 8. } else { 12. };
    content + 2. * side
}

#[test]
fn the_field_is_as_wide_as_what_it_shows_and_shows_less_only_when_the_whole_doesnt_fit() {
    for wanted in [wanted(), with_buttons()] {
        assert_eq!(
            fit(&wanted, &sizes_at(1100.))
                .field
                .map(|field| field.width),
            Some(FIELD)
        );
        for width in narrowing() {
            let fit = fit(&wanted, &sizes_at(width));
            let Some(field) = fit.field else {
                continue;
            };
            // The field has a pixel of slack, and a pixel more when that gives it the parity of
            // the window's width, so it starts on a whole pixel.
            let more = field.width - shown_width(&field);
            assert!((1. ..=2.).contains(&more), "at {width}: {fit:?}");
            let whole = (field.key, field.folder, field.branch) == (true, Some(100.), Some(120.));
            if !whole {
                assert!(
                    width / 2. - FIELD / 2. < 116. + 8.
                        || width / 2. + FIELD / 2. > field_end(width, &wanted, &fit),
                    "the whole field fits at {width}: {fit:?}"
                );
            }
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
    let seen: Vec<GivenUp> = widths()
        .rev()
        .map(|width| {
            let sizes = sizes_at(width);
            given_up(&fit(&with_buttons(), &sizes), &sizes)
        })
        .collect();
    assert!(
        seen.is_sorted(),
        "the toolbar gives back what it gave up: {seen:?}"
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
        ]
    );
}

#[test]
fn the_branch_and_then_the_folder_shorten_to_their_floors_before_the_key_goes() {
    let long = Wanted {
        folder: Some(200.),
        branch: Some(300.),
        ..with_buttons()
    };
    // In a window 724 wide the field has 200 from the window's middle to the Update button
    // less 8, so 400 less 53 at each side, the icons, the gaps and a pixel of slack leaves
    // 237 of text.
    let field = fit(&long, &sizes_at(724.)).field.unwrap();
    assert_eq!(
        (field.key, field.folder, field.branch),
        (true, Some(117.), Some(120.))
    );
}

#[test]
fn the_field_hides_rather_than_show_without_its_folder() {
    for wanted in [wanted(), with_buttons()] {
        for width in widths() {
            let fit = fit(&wanted, &sizes_at(width));
            assert!(
                fit.field.is_none_or(|field| field.folder.is_some()),
                "at {width}: {fit:?}"
            );
        }
    }
}

/// The buttons at the right end at font size 48 on Windows: a control of 112 for the Update
/// button's icon and for the Notifications button, and the window buttons of 138 after them.
/// The sidebar button ends at 72.
fn large(width: f32) -> (Wanted, Sizes) {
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
        ..sizes_at(width)
    };
    (wanted, sizes)
}

#[test]
fn the_buttons_at_the_right_never_come_within_8_of_the_sidebar_button() {
    for width in widths() {
        let (wanted, sizes) = large(width);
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

#[test]
fn the_notifications_button_hides_before_the_update_button_and_after_the_field() {
    let mut hid = false;
    for width in widths().rev() {
        let (wanted, sizes) = large(width);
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

/// The field with a folder at its floor of 90, its icon and the key: 16 + 8 + 90, and 53 at
/// each side.
const LEAST: f32 = 16. + 8. + 90. + 2. * 53.;

#[test]
fn the_field_is_never_narrower_than_with_a_folder_at_its_floor_its_icon_and_the_key() {
    for folder in [None, Some(20.)] {
        let wanted = Wanted {
            folder,
            branch: None,
            ..with_buttons()
        };
        let field = fit(&wanted, &sizes()).field.unwrap();
        assert_eq!(
            (field.left, field.width),
            (550. - LEAST / 2., LEAST),
            "with the folder {folder:?}"
        );
    }
    let without_a_key = Wanted {
        folder: None,
        branch: None,
        key: None,
        ..with_buttons()
    };
    let field = fit(&without_a_key, &sizes()).field.unwrap();
    assert_eq!(field.width, 16. + 8. + 90. + 2. * 12.);
}

/// The review of the fixes of ticket 15: at a scale of 125 % or 150 % the window is 1100.5
/// wide, and the field took its parity from 1101 and its middle from 1100.5, so its rounded
/// left edge moved its right end past the room, within 8 of the buttons.
#[test]
fn in_a_window_of_a_fractional_width_the_field_lies_on_whole_pixels_and_keeps_8_from_each_neighbour()
 {
    // An Update button of 109.75 puts the room's right end on 0.75 of a pixel.
    let wanted = Wanted {
        update: Some(ButtonWidths {
            label: 109.75,
            icon: 28.,
        }),
        ..with_buttons()
    };
    let mut shown = 0;
    for width in narrowing().map(|width| width + 0.5) {
        let fit = fit(&wanted, &sizes_at(width));
        let Some(field) = fit.field else {
            continue;
        };
        shown += 1;
        assert_eq!(field.width.fract(), 0., "at {width}: {fit:?}");
        assert_eq!(field.left.fract(), 0., "at {width}: {fit:?}");
        assert!(
            (field.left + field.width / 2. - width / 2.).abs() <= 0.5,
            "at {width}: {fit:?}"
        );
        assert!(field.left >= 116. + 8., "at {width}: {fit:?}");
        let end = match fit.update {
            Some(ButtonForm::Label) => width - 8. - 28. - 8. - 109.75 - 8.,
            _ => field_end(width, &wanted, &fit),
        };
        assert!(field.left + field.width <= end, "at {width}: {fit:?}");
    }
    assert!(shown > 0);
}

/// A snap of the field's edges to device pixels, which aren't whole logical pixels at a scale
/// of 125 % or 150 %, takes at most a pixel from its text, so the field has a pixel more than
/// what it shows.
#[test]
fn the_field_has_a_pixel_more_than_what_it_shows() {
    for width in narrowing().flat_map(|width| [width, width + 0.5]) {
        let fit = fit(&with_buttons(), &sizes_at(width));
        let Some(field) = fit.field else {
            continue;
        };
        assert!(
            field.width >= shown_width(&field) + 1.,
            "at {width}: {fit:?}"
        );
    }
}

#[test]
fn the_fields_width_and_left_edge_are_whole_pixels_with_its_middle_within_half_a_pixel_of_the_windows()
 {
    // At font size 13 an icon is 17 and the key caps lie 5.5 from the field's end.
    let wanted = Wanted {
        folder: Some(101.),
        branch: Some(57.),
        key: Some(40.5),
        ..with_buttons()
    };
    let whole = 2. * (5.5 + 40.5 + 8.) + 17. + 8. + 101. + 8. + 17. + 8. + 57.;
    let mut shown = 0;
    for width in narrowing() {
        let sizes = Sizes {
            icon: 17.,
            key_inset: 5.5,
            ..sizes_at(width)
        };
        let fit = fit(&wanted, &sizes);
        let Some(field) = fit.field else {
            continue;
        };
        shown += 1;
        assert_eq!(field.width.fract(), 0., "at {width}: {fit:?}");
        assert_eq!(field.left.fract(), 0., "at {width}: {fit:?}");
        assert!(
            (field.left + field.width / 2. - width / 2.).abs() <= 0.5,
            "at {width}: {fit:?}"
        );
        assert!(field.left >= 116. + 8., "at {width}: {fit:?}");
        assert!(
            field.left + field.width <= field_end(width, &wanted, &fit),
            "at {width}: {fit:?}"
        );
        if field.key && field.folder == wanted.folder && field.branch == wanted.branch {
            assert!(field.width >= whole, "the text is cut at {width}: {fit:?}");
        }
    }
    assert!(shown > 0);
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
fn the_palettes_box_keeps_its_middle_and_narrows_before_it_nears_an_edge() {
    let wide = PaletteRoom {
        middle: 676.,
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
        middle: 800.,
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
        middle: 200.,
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
        middle: 300.,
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
