//! The toolbar's items fit in the window with a long branch and long minimized titles, the
//! middle reaches over the sidebar before it cuts the folder or the branch, two
//! neighbouring items of a full toolbar are one gap apart, the last pill ends where the
//! rightmost terminal ends, and a right-click on the minimized bar goes no further. The window lays out with the real text system, so the text has its real
//! widths.

use gpui::{Bounds, Modifiers, MouseUpEvent, TestAppContext, TestDispatcher};

use super::*;
use crate::actions::{MinimizeTerminal, RenameTerminal};

/// A branch longer than any toolbar has room for.
const LONG_BRANCH: &str =
    "feature/ABC-1234-make-the-toolbar-handle-very-long-branch-names-gracefully";

/// Titles of 30 to 45 characters for the minimized terminals.
const LONG_TITLES: [&str; 4] = [
    "npm run dev -- --port 5173 --host 0.0.0.0",
    "cargo watch -x 'test --all-targets'",
    "tail -f /var/log/system.log | grep ruta",
    "ssh deploy@staging.example.com",
];

/// The debug selectors of the toolbar's items, from left to right.
const ITEMS: [&str; 12] = [
    "sidebar-label-files",
    "sidebar-label-changes",
    "toolbar-folder",
    "toolbar-branch",
    "commands-label",
    "minimized-0",
    "minimized-1",
    "minimized-2",
    "minimized-3",
    "minimized-more",
    "update-pill",
    "notifications-pill",
];

/// A test app whose windows lay text out with the platform's fonts, as the app does.
pub(super) fn app_with_real_text() -> TestAppContext {
    TestAppContext::build_with_text_system(TestDispatcher::new(0), None, crate::test_text_system())
}

/// A window in a repo on `LONG_BRANCH` with four terminals minimized under `LONG_TITLES`.
fn crowded_window(
    sidebar: bool,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let repo = testing::repo("toolbar-crowded", &[("a.txt", "a\n")]);
    testing::git(&repo, &["switch", "-q", "-c", LONG_BRANCH]);
    let (window, mut cx) = if sidebar {
        open(&repo, cx)
    } else {
        open_without_sidebar(&repo, cx)
    };
    for title in LONG_TITLES {
        press("cmd-t", &mut cx);
        cx.dispatch_action(RenameTerminal);
        testing::type_at_once(title, &mut cx);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    }
    assert_eq!(minimized(&window, &mut cx).len(), LONG_TITLES.len());
    wait_for("the toolbar shows the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.branch_label(cx).map(AsRef::as_ref) == Some(LONG_BRANCH)
            })
            .unwrap()
    });
    (window, cx)
}

/// The toolbar's items that show at `width`, with their bounds, from left to right.
fn items_at(width: f32, cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    cx.simulate_resize(size(px(width), px(600.)));
    cx.run_until_parked();
    let mut items: Vec<_> = ITEMS
        .into_iter()
        .filter_map(|item| cx.debug_bounds(item).map(|bounds| (item, bounds)))
        .collect();
    items.sort_by(|(_, a), (_, b)| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    items
}

/// Sets an Update, as a check would, so the toolbar has the update pill.
fn find_update(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        crate::updates::set_update(Some(crate::update::Update::example()), cx);
    });
}

/// Offers the hook with a missing settings file and starts Claude Code as a terminal would, so
/// the toolbar has the notifications pill.
fn offer_claude_notifications(cx: &mut VisualTestContext) {
    let path = testing::folder("toolbar-claude-notifications").join("settings.json");
    cx.update(|_, cx| {
        crate::claude_notifications::start_at(path, cx);
        crate::claude_notifications::claude_code_started(cx);
    });
    cx.run_until_parked();
}

/// Checks that no two of the toolbar's items overlap and none passes the window's edges at
/// each width, with the update pill when `update` and the notifications pill when
/// `claude_notifications`.
fn assert_items_fit(sidebar: bool, update: bool, claude_notifications: bool) {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(sidebar, &mut app);
    if update {
        find_update(&mut cx);
    }
    if claude_notifications {
        offer_claude_notifications(&mut cx);
    }
    for width in [400., 800., 1800.] {
        let items = items_at(width, &mut cx);
        assert!(
            items.iter().any(|(item, _)| *item == "minimized-more"),
            "the bar counts the entries it leaves out at {width}: {items:?}"
        );
        for (item, bounds) in &items {
            assert!(
                f32::from(bounds.left()) >= 0. && f32::from(bounds.right()) <= width,
                "{item} passes the edge at {width}: {bounds:?}"
            );
        }
        for pair in items.windows(2) {
            let [(left_item, left), (right_item, right)] = pair else {
                unreachable!("windows(2) gives pairs");
            };
            assert!(
                left.right() <= right.left(),
                "{left_item} overlaps {right_item} at {width}: {left:?} and {right:?}"
            );
        }
    }
}

/// A title too wide for the minimized bar shows 22 characters and the ellipsis, and its box is
/// as wide as that text, so its key is as far from it as from a whole title
/// (`docs/design.md`, Minimized terminals). The first title has a space as its 23rd
/// character, which the cut leaves out, and the second has none.
#[test]
fn a_cut_title_in_the_minimized_bar_is_as_wide_as_its_22_characters_and_the_ellipsis() {
    let titles = [
        "A title that a program set which is far too long",
        "abcdefghijklmnopqrstuvwxyz0123456789",
    ];
    let mut app = app_with_real_text();
    let (_window, mut cx) = open_without_sidebar(&testing::folder("toolbar-cut-title"), &mut app);
    for title in titles {
        press("cmd-t", &mut cx);
        cx.dispatch_action(RenameTerminal);
        testing::type_at_once(title, &mut cx);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    }
    cx.simulate_resize(size(px(1800.), px(600.)));
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.run_until_parked();
        for (position, title) in titles.iter().enumerate() {
            let cut: String = title.chars().take(22).chain(['…']).collect();
            let width = cx
                .update(|window, cx| look::text_width(&cut, gpui::FontWeight::NORMAL, window, cx));
            let shown = cx
                .debug_bounds(format!("minimized-title-{position}").leak())
                .unwrap();
            // The layout rounds a box to whole pixels, and a character is 7.4 or more.
            assert!(
                (f32::from(shown.size.width) - width).abs() < 1.,
                "at a change of {change}, {title:?} is {shown:?} wide, and {cut:?} is {width}"
            );
        }
    }
}

/// The toolbar draws on every frame, and a cut shapes the title again, so the minimized bar
/// keeps a cut title while the title and the font stay, also when another terminal is
/// minimized, and cuts it again at another font size. A cut that ran again would make a new
/// string.
#[test]
fn the_minimized_bar_cuts_a_title_again_only_when_the_font_changes() {
    let title = "A title that a program set which is far too long";
    let mut app = app_with_real_text();
    let (window, mut cx) = open_without_sidebar(&testing::folder("toolbar-kept-cut"), &mut app);
    let minimize = |title: &str, cx: &mut VisualTestContext| {
        press("cmd-t", cx);
        cx.dispatch_action(RenameTerminal);
        testing::type_at_once(title, cx);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    };
    let shown = |cx: &mut VisualTestContext| {
        let position = minimized(&window, cx)
            .iter()
            .position(|terminal| terminal.title == title)
            .unwrap();
        window
            .read_with(cx, |this, _| this.shown_titles.titles()[position].clone())
            .unwrap()
    };
    minimize(title, &mut cx);
    let cut = shown(&mut cx);
    assert!(cut.ends_with('…'), "{cut:?} isn't cut");
    let same = |other: &SharedString| other.as_ptr() == cut.as_ptr();
    cx.simulate_resize(size(px(1200.), px(600.)));
    cx.run_until_parked();
    assert!(
        same(&shown(&mut cx)),
        "a frame with the same titles cuts again"
    );
    minimize("short", &mut cx);
    assert_eq!(minimized(&window, &mut cx).len(), 2);
    assert!(
        same(&shown(&mut cx)),
        "another minimized terminal cuts again"
    );
    cx.update(|_, cx| settings::set_font_size_change(4, cx));
    cx.run_until_parked();
    let bigger = shown(&mut cx);
    assert!(
        !same(&bigger) && bigger.ends_with('…'),
        "a change of the font size keeps {bigger:?}"
    );
}

#[test]
fn the_toolbar_items_fit_beside_the_sidebar_at_every_width() {
    assert_items_fit(true, false, false);
}

#[test]
fn the_toolbar_items_fit_without_the_sidebar_at_every_width() {
    assert_items_fit(false, false, false);
}

#[test]
fn the_toolbar_items_and_the_update_pill_fit_at_every_width() {
    assert_items_fit(true, true, false);
    assert_items_fit(false, true, false);
}

#[test]
fn the_toolbar_items_and_both_pills_fit_at_every_width() {
    assert_items_fit(true, true, true);
    assert_items_fit(false, true, true);
}

/// At font size 16 in a window 1100 wide, the notifications pill leaves the middle less room
/// right of the sidebar than the folder and the branch keep at their floors. The space over
/// the sidebar right of its labels holds them, so neither hides.
#[test]
fn the_folder_and_the_branch_take_the_room_over_the_sidebar_before_they_hide() {
    let mut app = app_with_real_text();
    let repo = testing::repo("toolbar-over-sidebar", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, &mut app);
    wait_for("the toolbar has the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| this.branch_label(cx).is_some())
            .unwrap()
    });
    cx.update(|_, cx| settings::set_font_size_change(4, cx));
    offer_claude_notifications(&mut cx);
    let items = items_at(1100., &mut cx);
    let shown: Vec<&str> = items.iter().map(|(item, _)| *item).collect();
    assert_eq!(
        shown,
        [
            "sidebar-label-files",
            "sidebar-label-changes",
            "toolbar-folder",
            "toolbar-branch",
            "commands-label",
            "notifications-pill",
        ]
    );
    for pair in items.windows(2) {
        let [(left_item, left), (right_item, right)] = pair else {
            unreachable!("windows(2) gives pairs");
        };
        assert!(
            left.right() <= right.left(),
            "{left_item} overlaps {right_item}: {left:?} and {right:?}"
        );
    }
}

/// In a full toolbar, with the sidebar at its least width, a minimized entry and both pills,
/// two neighbouring items are `BAR_ITEM_GAP` apart, in one part and across two parts
/// (`docs/design.md`, Toolbar). The 20 characters that the sidebar keeps at least may put its
/// edge past its labels, and then the folder starts `BAR_PART_PADDING` after that edge.
#[test]
fn neighbouring_items_of_a_full_toolbar_are_one_gap_apart() {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(true, &mut app);
    find_update(&mut cx);
    offer_claude_notifications(&mut cx);
    cx.update(|_, cx| settings::set_sidebar_width(Some(1), cx));
    let items = items_at(1400., &mut cx);
    let shown: Vec<&str> = items.iter().map(|(item, _)| *item).collect();
    assert_eq!(
        shown,
        [
            "sidebar-label-files",
            "sidebar-label-changes",
            "toolbar-folder",
            "toolbar-branch",
            "commands-label",
            "minimized-0",
            "minimized-more",
            "update-pill",
            "notifications-pill",
        ]
    );
    let sidebar_edge = f32::from(cx.debug_bounds("sidebar").unwrap().right());
    for pair in items.windows(2) {
        let [(left_item, left), (right_item, right)] = pair else {
            unreachable!("windows(2) gives pairs");
        };
        let left_end = f32::from(left.right());
        let expected = if *right_item == "toolbar-folder" {
            look::BAR_ITEM_GAP.max(sidebar_edge + look::BAR_PART_PADDING - left_end)
        } else {
            look::BAR_ITEM_GAP
        };
        let gap = f32::from(right.left()) - left_end;
        // The layout rounds each edge to a device pixel, half a pixel on the test's screen.
        assert!(
            (gap - expected).abs() <= 1.,
            "{left_item} to {right_item} is {gap}, not {expected}: {items:?}"
        );
    }
}

#[test]
fn the_notifications_pill_drops_its_label_and_hides_before_the_update_pill_drops_its_label() {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(false, &mut app);
    find_update(&mut cx);
    offer_claude_notifications(&mut cx);
    // A pill that hides has the width 0.
    let width = |item: &str, items: &[(&str, Bounds<Pixels>)]| {
        items
            .iter()
            .find(|(shown, _)| *shown == item)
            .map_or(0., |(_, bounds)| f32::from(bounds.size.width))
    };
    let wide = items_at(1800., &mut cx);
    let (update_label, bell_label) = (
        width("update-pill", &wide),
        width("notifications-pill", &wide),
    );
    let widths: Vec<(f32, f32)> = (100..1800)
        .step_by(10)
        .map(|room| {
            let items = items_at(room as f32, &mut cx);
            (
                width("update-pill", &items),
                width("notifications-pill", &items),
            )
        })
        .collect();
    assert!(
        widths
            .iter()
            .all(|&(update, bell)| update >= update_label || bell == 0.),
        "the update pill drops its label only after the notifications pill hides: {widths:?}"
    );
    assert!(
        widths
            .iter()
            .any(|&(update, bell)| update >= update_label && bell > 0. && bell < bell_label),
        "some width shows the update pill's label and the notifications pill's icon: {widths:?}"
    );
    assert!(
        widths
            .iter()
            .any(|&(update, bell)| update >= update_label && bell == 0.),
        "some width shows the update pill's label without the notifications pill: {widths:?}"
    );
}

#[test]
fn the_update_pill_keeps_its_label_until_only_the_more_entry_is_left_beside_it() {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(false, &mut app);
    find_update(&mut cx);
    let pill_width = |items: &[(&str, Bounds<Pixels>)]| {
        items
            .iter()
            .find(|(item, _)| *item == "update-pill")
            .map(|(_, bounds)| f32::from(bounds.size.width))
            .expect("the toolbar has the update pill")
    };
    let with_label = pill_width(&items_at(1800., &mut cx));
    for width in (100..1800).step_by(50) {
        let items = items_at(width as f32, &mut cx);
        let others_show = items
            .iter()
            .any(|(item, _)| !matches!(*item, "minimized-more" | "update-pill"));
        if others_show {
            assert_eq!(pill_width(&items), with_label, "at {width}: {items:?}");
        }
    }
    let narrowest = items_at(100., &mut cx);
    assert!(
        pill_width(&narrowest) < with_label,
        "the pill drops its label: {narrowest:?}"
    );
}

#[gpui::test]
fn the_last_pills_box_ends_where_the_rightmost_terminals_box_ends(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("toolbar-right-end"), cx);
    let terminal = focused(&window, &mut cx);
    find_update(&mut cx);
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        let edge = bounds(format!("terminal-{}: focused", terminal.0).leak(), &mut cx).right();
        assert_eq!(
            bounds("update-pill", &mut cx).right(),
            edge,
            "the update pill alone at a change of {change}"
        );
    }
    offer_claude_notifications(&mut cx);
    let edge = bounds(format!("terminal-{}: focused", terminal.0).leak(), &mut cx).right();
    assert_eq!(
        bounds("notifications-pill", &mut cx).right(),
        edge,
        "the notifications pill after the update pill"
    );
}

/// Sends a press and a release of `button` at the centre of `bounds`, as the platform does for
/// a quick click, which comes before the window draws again, and gives whether each one went on
/// past the window's elements. On Windows an event that goes on over the toolbar reaches the
/// system, which opens its window menu for a right-click on a title bar.
fn click_goes_on(
    button: MouseButton,
    bounds: Bounds<Pixels>,
    cx: &mut VisualTestContext,
) -> [bool; 2] {
    let position = bounds.center();
    let events = [
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
        }),
    ];
    let results = cx.update(|window, cx| events.map(|event| window.dispatch_event(event, cx)));
    cx.run_until_parked();
    results.map(|result| result.propagate)
}

#[test]
fn a_right_click_on_the_more_entry_stops_there_and_opens_nothing() {
    let mut app = app_with_real_text();
    let (window, mut cx) = crowded_window(false, &mut app);
    let items = items_at(800., &mut cx);
    let bounds = |item: &str| {
        items
            .iter()
            .find(|(shown, _)| *shown == item)
            .map(|(_, bounds)| *bounds)
            .unwrap()
    };
    let has_open_box = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, _| this.over_grid.open_box().is_some())
            .unwrap()
    };
    assert_eq!(
        click_goes_on(MouseButton::Right, bounds("minimized-more"), &mut cx),
        [false, false]
    );
    assert!(!has_open_box(&mut cx));

    // The release of a right-click on an entry stops there too, though its menu opened.
    assert_eq!(
        click_goes_on(MouseButton::Right, bounds("minimized-0"), &mut cx),
        [false, false]
    );
    press("escape", &mut cx);
    assert!(!has_open_box(&mut cx));

    click_goes_on(MouseButton::Left, bounds("minimized-more"), &mut cx);
    assert!(
        window
            .read_with(&cx, |this, _| this.palette().is_some())
            .unwrap()
    );
}

/// The bounds of the toolbar's folder and of the "Commands" label. Both change when the label
/// loses its key, because the toolbar centers the shorter middle.
pub(super) fn middle_of_toolbar(cx: &mut VisualTestContext) -> [Bounds<Pixels>; 2] {
    ["toolbar-folder", "commands-label"].map(|item| {
        cx.debug_bounds(item)
            .unwrap_or_else(|| panic!("the toolbar shows {item}"))
    })
}

#[gpui::test]
fn the_commands_label_keeps_its_key_while_a_sidebar_entry_is_dragged(cx: &mut TestAppContext) {
    let repo = testing::repo("toolbar-drag-entry", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let terminal = focused(&window, &mut cx);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        cx.debug_bounds("sidebar-entry-0").is_some()
    });
    let still = middle_of_toolbar(&mut cx);

    let from = cx.debug_bounds("sidebar-entry-0").unwrap().center();
    let to = title_bounds(terminal, &mut cx).bottom_left() + gpui::point(px(40.), px(40.));
    let none = Modifiers::default();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    // The toolbar reads the key from the frame before, so the second step shows the first.
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_move(to + gpui::point(px(1.), px(0.)), MouseButton::Left, none);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| cx.has_active_drag()),
        "the entry is dragged"
    );
    assert_eq!(middle_of_toolbar(&mut cx), still);

    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
}

/// The bounds of `item` among `items`, if it shows.
fn bounds_of(item: &str, items: &[(&str, Bounds<Pixels>)]) -> Option<Bounds<Pixels>> {
    items
        .iter()
        .find_map(|(shown, bounds)| (*shown == item).then_some(*bounds))
}

/// Checks that the folder starts `BAR_ITEM_GAP` after the sidebar's labels among the toolbar's
/// `items` at `width`.
fn folder_starts_one_gap_after_the_labels(width: u32, items: &[(&str, Bounds<Pixels>)]) {
    let [Some(labels), Some(folder)] =
        ["sidebar-label-changes", "toolbar-folder"].map(|item| bounds_of(item, items))
    else {
        panic!("the toolbar shows the labels and the folder at {width}: {items:?}");
    };
    let gap = f32::from(folder.left()) - f32::from(labels.right());
    // The layout rounds each edge to a device pixel, half a pixel on the test's screen.
    assert!(
        (gap - look::BAR_ITEM_GAP).abs() <= 1.,
        "the folder starts {gap} after the sidebar's labels at {width}: {items:?}"
    );
}

/// At font size 16, with two minimized terminals and the notifications pill, the toolbar gives
/// up space in the order of `docs/design.md`, Toolbar. While the folder and the branch show,
/// each keeps its floor or its whole text. The middle reaches all the way over the sidebar,
/// until the folder starts `BAR_ITEM_GAP` after the sidebar's labels, before the bar leaves
/// out an entry and before the branch hides. The test's folder is a long path that shows its
/// floor.
#[test]
fn the_middle_reaches_over_the_sidebar_before_it_cuts_the_folder_or_the_branch() {
    let mut app = app_with_real_text();
    let repo = testing::repo("toolbar-reach", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, &mut app);
    wait_for("the toolbar has the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| this.branch_label(cx).is_some())
            .unwrap()
    });
    for _ in 0..2 {
        press("cmd-t", &mut cx);
        cx.dispatch_action(MinimizeTerminal);
    }
    assert_eq!(minimized(&window, &mut cx).len(), 2);
    cx.update(|_, cx| settings::set_font_size_change(4, cx));
    offer_claude_notifications(&mut cx);
    let (folder, branch) = window
        .read_with(&cx, |this, cx| {
            (
                this.focused_folder_label(cx).unwrap(),
                this.branch_label(cx).unwrap().to_string(),
            )
        })
        .unwrap();
    let (folder_floor, folder_width, branch_width) = cx.update(|window, cx| {
        let width = |text: &str| look::text_width(text, look::TEXT_WEIGHT, window, cx);
        (
            look::scaled(look::FOLDER_FLOOR, cx),
            width(&folder),
            width(&branch),
        )
    });
    let mut seen = [false; 2];
    for width in (700..=1400).rev().step_by(5) {
        let items = items_at(width as f32, &mut cx);
        let shown = |item| bounds_of(item, &items).map(|bounds| f32::from(bounds.size.width));
        match (shown("toolbar-folder"), shown("toolbar-branch")) {
            (Some(shown_folder), Some(shown_branch)) => {
                seen[0] = true;
                assert!(
                    shown_folder >= folder_width.min(folder_floor) - 1.,
                    "the folder {folder:?} is cut below its floor of {folder_floor} at \
                     {width}: {items:?}"
                );
                assert!(
                    shown_branch >= branch_width - 1.,
                    "the branch {branch:?} of {branch_width} is cut at {width}: {items:?}"
                );
            }
            (Some(_), None) => {
                seen[1] = true;
                folder_starts_one_gap_after_the_labels(width, &items);
            }
            (None, _) => {}
        }
    }
    assert_eq!(
        seen,
        [true, true],
        "some width shows the folder and the branch, and some the folder alone"
    );
    // At 1140 on macOS the bar holds an entry within its cap and leaves out both. Linux draws
    // the toolbar's text in DejaVu Sans Mono with longer key labels, so its widths differ.
    if cfg!(target_os = "macos") {
        let items = items_at(1140., &mut cx);
        let shown: Vec<&str> = items.iter().map(|(item, _)| *item).collect();
        assert!(
            shown.contains(&"toolbar-branch")
                && shown.contains(&"minimized-more")
                && !shown.contains(&"minimized-0"),
            "{items:?}"
        );
        folder_starts_one_gap_after_the_labels(1140, &items);
    }
}
