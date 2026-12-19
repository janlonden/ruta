//! The Command palette's box at font size 12 and 16, from `docs/design.md`, section "Command
//! palette": it opens 24 under the Toolbar on the window's middle with its own field at its top,
//! the Palette field stays as it is and a click on it closes the palette, a row's icon lies under
//! the field's icon and its key ends 12 from the box's edge, and the box shows at most 12 rows,
//! headings counted.

use gpui::{Bounds, TestAppContext};

use super::system::{SIZES, assert_near, set_font_size};
use super::*;

/// The palette's box is 580 wide at the default font size.
const BOX_WIDTH: f32 = 580.;

/// A window 1100 by 700 pixels with the sidebar.
fn wide_window(name: &str, cx: &mut TestAppContext) -> VisualTestContext {
    let (_window, cx) = open(&testing::folder(name), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    cx
}

/// The debug selector of the palette's row or heading at `index`, when one shows there.
fn shown_row(index: usize, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    let row: &'static str = format!("palette-row-{index}").leak();
    let heading: &'static str = format!("palette-heading-{index}").leak();
    cx.debug_bounds(row).or_else(|| cx.debug_bounds(heading))
}

/// The keys that open the palette on each scope, and "Choose theme" from the palette and from
/// the row "Theme for dark" of Settings, each with what the test types after them.
const OPENED: [(&str, &str, &str); 8] = [
    ("All", "cmd-shift-p", ""),
    ("Terminals", "cmd-shift-p tab", ""),
    ("Commands", "cmd-shift-p tab tab", ""),
    ("Files", "cmd-p", ""),
    ("In files", "cmd-shift-f", ""),
    ("Settings", "cmd-,", ""),
    ("Choose theme", "cmd-shift-p", "choose theme"),
    ("Choose theme from Settings", "cmd-,", "theme for dark"),
];

/// Opens the palette as `keys` and `typed` of `OPENED` say.
fn open_palette(keys: &str, typed: &str, cx: &mut VisualTestContext) {
    press(keys, cx);
    if !typed.is_empty() {
        type_line(typed, cx);
    }
}

#[gpui::test]
fn the_box_starts_24_under_the_toolbar_on_the_windows_middle_in_every_scope_and_in_choose_theme(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("palette-box-place", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        for (shown, keys, typed) in OPENED {
            let at = format!("in {shown} at size {font_size}");
            let toolbar = bounds("toolbar", &mut cx);
            open_palette(keys, typed, &mut cx);
            let palette = bounds("palette-box", &mut cx);
            assert_near(
                palette.top() - toolbar.bottom(),
                24.,
                &format!("the box under the toolbar {at}"),
            );
            assert_near(palette.center().x, 550., &format!("the box's middle {at}"));
            assert_near(
                palette.size.width,
                (BOX_WIDTH * font_size / 12.).round(),
                &format!("the box's width {at}"),
            );
            let field = bounds("palette-query", &mut cx);
            assert_near(
                field.top() - palette.top(),
                4.,
                &format!("the field at the box's top {at}"),
            );
            assert_near(
                field.left() - palette.left(),
                4.,
                &format!("the box left of the field {at}"),
            );
            assert_near(
                palette.right() - field.right(),
                4.,
                &format!("the box right of the field {at}"),
            );
            press("escape escape", &mut cx);
        }
    }
}

#[gpui::test]
fn the_palette_field_keeps_its_bounds_while_the_palette_is_open(cx: &mut TestAppContext) {
    let mut cx = wide_window("palette-box-field", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        for (shown, keys, typed) in OPENED {
            let at = format!("in {shown} at size {font_size}");
            let closed = bounds("palette-field", &mut cx);
            open_palette(keys, typed, &mut cx);
            assert_eq!(bounds("palette-field", &mut cx), closed, "{at}");
            press("escape escape", &mut cx);
        }
    }
}

#[gpui::test]
fn a_click_on_the_palette_field_closes_the_open_palette_and_gives_the_keyboard_back(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("palette-box-field-click"), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    let terminal = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        for (shown, keys, typed) in OPENED {
            let at = format!("in {shown} at size {font_size}");
            open_palette(keys, typed, &mut cx);
            click("palette-field", 1, &mut cx);
            assert!(!palette_is_open(&window, &mut cx), "the palette {at}");
            assert!(
                window
                    .read_with(&cx, |this, _| this.theme_picker().is_none())
                    .unwrap(),
                "Choose theme {at}"
            );
            assert!(has_keyboard(&window, terminal, &mut cx), "{at}");
        }
    }
}

/// The place of the row of keys in the open box: its left edge, right edge and bottom from the
/// box's, and its height.
fn keys_place(cx: &mut VisualTestContext) -> [Pixels; 4] {
    let palette = bounds("palette-box", cx);
    let keys = bounds("palette-keys", cx);
    [
        keys.left() - palette.left(),
        palette.right() - keys.right(),
        palette.bottom() - keys.bottom(),
        keys.size.height,
    ]
}

#[gpui::test]
fn settings_and_choose_theme_show_the_row_of_keys_where_files_shows_it_under_the_explanation(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("palette-box-keys", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-p", &mut cx);
        let files = keys_place(&mut cx);
        let footer = bounds("palette-footer", &mut cx);
        assert_eq!(
            bounds("palette-keys", &mut cx),
            footer,
            "at size {font_size}"
        );
        press("escape", &mut cx);
        for (shown, keys, typed) in OPENED {
            let at = format!("in {shown} at size {font_size}");
            open_palette(keys, typed, &mut cx);
            assert_eq!(keys_place(&mut cx), files, "the row of keys {at}");
            if shown == "Settings" {
                let explanation = bounds("settings-explanation", &mut cx);
                let row = bounds("palette-keys", &mut cx);
                assert!(
                    explanation.bottom() <= row.top(),
                    "the explanation ends at {:?} under the row's top {:?} {at}",
                    explanation.bottom(),
                    row.top()
                );
                assert!(
                    bounds("palette-footer", &mut cx).contains(&explanation.origin),
                    "the explanation lies in the footer {at}"
                );
            }
            press("escape escape", &mut cx);
        }
    }
}

#[gpui::test]
fn files_and_in_files_show_in_the_palettes_box_and_the_count_ends_12_from_its_edge(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("palette-box-files");
    testing::write(&folder, "a.txt", "needle\n");
    let (window, mut cx) = open(&folder, cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    wait_for("the sidebar follows the folder", &mut cx, |cx| {
        super::sidebar::root(&window, cx).as_deref() == Some(folder.as_path())
    });
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-shift-p", &mut cx);
        let all = bounds("palette-box", &mut cx);
        press("escape", &mut cx);
        for keys in ["cmd-p", "cmd-shift-f"] {
            press(keys, &mut cx);
            let scope = bounds("palette-box", &mut cx);
            assert_eq!(
                (scope.origin, scope.size.width),
                (all.origin, all.size.width),
                "{keys} {at}"
            );
        }
        cx.simulate_input("needle");
        wait_for("the search counts the line", &mut cx, |cx| {
            cx.debug_bounds("palette-count").is_some()
                && window
                    .read_with(cx, |this, cx| {
                        this.palette().unwrap().read(cx).palette().count()
                    })
                    .unwrap()
                    .as_deref()
                    == Some("1 in 1 file")
        });
        assert_near(
            all.right() - bounds("palette-count", &mut cx).right(),
            12.,
            &format!("the count {at}"),
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn in_a_narrow_window_the_box_keeps_8_from_the_windows_edges_also_beside_the_window_buttons(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = open_without_sidebar(&testing::folder("palette-box-narrow"), cx);
    cx.simulate_resize(size(px(500.), px(700.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-shift-p", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        assert_near(palette.left(), 8., &format!("the box's left {at}"));
        assert_near(palette.right(), 492., &format!("the box's right {at}"));
        press("escape", &mut cx);
    }
}

/// With an empty query the scope All shows the heading "Terminals", the window's one terminal,
/// the heading "Commands" and then "New terminal" with its key.
const NEW_TERMINAL_ROW: usize = 3;

#[gpui::test]
fn a_rows_icon_lies_under_the_fields_icon_at_12_and_its_key_ends_12_from_the_boxs_edge(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("palette-box-row", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-shift-p", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        let field_icon = bounds("palette-query-icon", &mut cx);
        assert_near(
            field_icon.left() - palette.left(),
            12.,
            &format!("the field's icon {at}"),
        );
        let command_icon: &'static str = format!("palette-lead-{NEW_TERMINAL_ROW}").leak();
        let terminal_mark = "palette-lead-1";
        for lead in [command_icon, terminal_mark] {
            let lead = bounds(lead, &mut cx);
            assert_eq!(lead.left(), field_icon.left(), "a row's icon {at}");
            assert_eq!(lead.size.width, field_icon.size.width, "a row's icon {at}");
        }
        let key: &'static str = format!("palette-key-{NEW_TERMINAL_ROW}").leak();
        assert_near(
            palette.right() - bounds(key, &mut cx).right(),
            12.,
            &format!("a row's key {at}"),
        );
        let row: &'static str = format!("palette-row-{NEW_TERMINAL_ROW}").leak();
        assert_near(
            bounds(row, &mut cx).size.height,
            (32. * font_size / 12.).round(),
            &format!("a row's height {at}"),
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_box_shows_at_most_12_rows_headings_counted(cx: &mut TestAppContext) {
    // 700 high, the box at size 16 has room for 10 rows under the toolbar.
    let mut cx = wide_window("palette-box-rows", cx);
    cx.simulate_resize(size(px(1100.), px(800.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        let shown: Vec<Bounds<Pixels>> = (0..40)
            .filter_map(|index| shown_row(index, &mut cx))
            .collect();
        assert_eq!(shown.len(), 12, "at size {font_size}");
        let palette = bounds("palette-box", &mut cx);
        let footer = bounds("palette-footer", &mut cx);
        assert!(
            shown.iter().all(|row| row.bottom() <= footer.top()),
            "the rows lie above the footer at size {font_size}"
        );
        assert!(footer.bottom() <= palette.bottom(), "at size {font_size}");
        assert_near(
            footer.size.height,
            (32. * font_size / 12.).round(),
            &format!("the footer's height at size {font_size}"),
        );
        press("escape", &mut cx);
    }
}

/// Asserts that the box draws whole rows above its footer and the row of `selected` among
/// them, while Down moves the selection over the first 12 rows.
fn assert_the_rows_fit(
    selected: impl Fn(&mut VisualTestContext) -> usize,
    font_size: f32,
    at: &str,
    cx: &mut VisualTestContext,
) {
    let row_height = (32. * font_size / 12.).round();
    for _ in 0..12 {
        let footer = bounds("palette-footer", cx);
        let palette = bounds("palette-box", cx);
        assert!(footer.bottom() <= palette.bottom(), "the footer {at}");
        for index in 0..60 {
            if let Some(shown) = shown_row(index, cx) {
                assert!(shown.bottom() <= footer.top(), "row {index} {at}");
            }
            let row: &'static str = format!("palette-row-{index}").leak();
            if let Some(row) = cx.debug_bounds(row) {
                assert_near(row.size.height, row_height, &format!("row {index} {at}"));
            }
        }
        let selected = selected(cx);
        assert!(
            shown_row(selected, cx).is_some(),
            "the selected row {selected} shows {at}"
        );
        press("down", cx);
    }
}

#[gpui::test]
fn in_a_short_window_the_box_shows_only_the_rows_that_fit_and_the_selected_one_among_them(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("palette-box-short"), cx);
    cx.simulate_resize(size(px(1100.), px(400.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-shift-p", &mut cx);
        let palette_selected = |cx: &mut VisualTestContext| {
            window
                .read_with(cx, |this, cx| {
                    this.palette().unwrap().read(cx).palette().selected_index()
                })
                .unwrap()
        };
        assert_the_rows_fit(
            palette_selected,
            font_size,
            &format!("in All {at}"),
            &mut cx,
        );
        type_line("choose theme", &mut cx);
        let theme_selected = |cx: &mut VisualTestContext| {
            window
                .read_with(cx, |this, cx| {
                    this.theme_picker()
                        .unwrap()
                        .read(cx)
                        .picker()
                        .selected_index()
                })
                .unwrap()
        };
        assert_the_rows_fit(
            theme_selected,
            font_size,
            &format!("in Themes {at}"),
            &mut cx,
        );
        press("escape", &mut cx);
    }
}

/// Asserts that every row of Settings that the box draws ends above the footer, while Down
/// moves the selection over every row and the selected row shows.
fn assert_the_settings_fit(
    window: &WindowHandle<RutaWindow>,
    at: &str,
    cx: &mut VisualTestContext,
) {
    for _ in 0..13 {
        let footer = bounds("palette-footer", cx);
        for index in 0..13 {
            if let Some(shown) = shown_row(index, cx) {
                assert!(
                    shown.bottom() <= footer.top(),
                    "row {index} ends at {:?} under the footer's top {:?} {at}",
                    shown.bottom(),
                    footer.top()
                );
            }
        }
        let selected = window
            .read_with(cx, |this, cx| {
                this.palette().unwrap().read(cx).palette().selected_index()
            })
            .unwrap();
        assert!(
            shown_row(selected, cx).is_some(),
            "the selected row {selected} shows {at}"
        );
        press("down", cx);
    }
}

#[gpui::test]
fn in_a_short_window_the_rows_of_settings_with_a_problem_under_one_fit_above_the_footer(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("palette-box-problem"), cx);
    cx.simulate_resize(size(px(1100.), px(400.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        change_config(
            &format!("notify-after-seconds = \"soon\"\n[font]\nsize = {font_size}"),
            &mut cx,
        );
        press("cmd-,", &mut cx);
        assert_the_settings_fit(&window, &format!("at size {font_size}"), &mut cx);
        press("escape", &mut cx);
    }
}

/// Asserts that `inner` starts inside the box and ends above the top of `under`, and that the
/// row of keys ends inside the box.
fn assert_above(
    inner: Bounds<Pixels>,
    under: &'static str,
    what: &str,
    at: &str,
    cx: &mut VisualTestContext,
) {
    let palette = bounds("palette-box", cx);
    let under_top = bounds(under, cx).top();
    let keys = bounds("palette-keys", cx);
    assert!(
        inner.top() >= palette.top(),
        "{what} starts in the box {at}"
    );
    assert!(
        inner.bottom() <= under_top,
        "{what} ends at {:?} under the top {:?} of {under} {at}",
        inner.bottom(),
        under_top
    );
    assert!(
        keys.bottom() <= palette.bottom(),
        "the row of keys ends at {:?} under the box's bottom {:?} {at}",
        keys.bottom(),
        palette.bottom()
    );
}

#[gpui::test]
fn in_a_short_window_the_selected_setting_and_its_problem_lie_above_the_footer_and_its_explanation_above_the_keys(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("palette-box-keys-short"), cx);
    cx.simulate_resize(size(px(1100.), px(400.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        change_config(
            &format!("notify-after-seconds = \"soon\"\n[font]\nsize = {font_size}"),
            &mut cx,
        );
        press("cmd-,", &mut cx);
        for step in 0..13 {
            let at = format!("{step} rows down at size {font_size}");
            let selected = window
                .read_with(&cx, |this, cx| {
                    this.palette().unwrap().read(cx).palette().selected_index()
                })
                .unwrap();
            let row = bounds(format!("palette-row-{selected}").leak(), &mut cx);
            assert_above(row, "palette-footer", "the selected row", &at, &mut cx);
            if let Some(problem) = cx.debug_bounds("setting-problem-notify-after-seconds") {
                assert_above(problem, "palette-footer", "the problem", &at, &mut cx);
            }
            let explanation = bounds("settings-explanation", &mut cx);
            assert_above(explanation, "palette-keys", "the explanation", &at, &mut cx);
            press("down", &mut cx);
        }
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn in_a_narrow_short_window_the_rows_of_settings_fit_above_an_explanation_that_wraps(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-box-wraps"), cx);
    cx.simulate_resize(size(px(400.), px(520.)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-,", &mut cx);
        assert_the_settings_fit(&window, &format!("at size {font_size}"), &mut cx);
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn in_a_short_window_problems_of_rows_out_of_view_take_no_room_from_the_rows_of_settings(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = open(&testing::folder("palette-box-problems-out-of-view"), cx);
    let height = 360.;
    cx.simulate_resize(size(px(1100.), px(height)));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        change_config(
            &format!(
                "check-for-updates = 1979-05-27\nnotify-after-seconds = 1979-05-27\n\
                 [font]\nsize = {font_size}"
            ),
            &mut cx,
        );
        press("cmd-,", &mut cx);
        let last = (0..13)
            .filter_map(|index| shown_row(index, &mut cx).map(|row| (index, row)))
            .last()
            .unwrap();
        assert!(last.0 < 9, "a row with a problem shows {at}");
        let left = height - 24. - f32::from(bounds("palette-box", &mut cx).bottom());
        let row = (32. * font_size / 12.).round();
        assert!(
            left < row,
            "{left} pixels under the box have room for another row {at}"
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn in_the_shortest_window_the_box_ends_8_above_the_windows_bottom_and_shows_a_row(
    cx: &mut TestAppContext,
) {
    let height = crate::look::MIN_WINDOW_HEIGHT;
    let (_window, mut cx) = open(&testing::folder("palette-box-shortest"), cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.simulate_resize(size(px(1100.), px(height)));
        cx.run_until_parked();
        for (shown, keys, typed) in OPENED {
            let at = format!("in {shown} at size {font_size}");
            open_palette(keys, typed, &mut cx);
            let palette = bounds("palette-box", &mut cx);
            let footer = bounds("palette-footer", &mut cx);
            assert!(
                f32::from(palette.bottom()) <= height - 8. + 0.01,
                "the box ends at {:?} {at}",
                palette.bottom()
            );
            let field = bounds("palette-query", &mut cx);
            assert_near(
                field.size.height,
                (28. * font_size / 12.).round(),
                &format!("the field's height {at}"),
            );
            // The footer of Settings, with its explanation and its row of keys, is too high
            // for this window, so the box cuts it and keeps the selected row.
            if shown == "Settings" {
                let row = bounds("palette-row-0", &mut cx);
                assert!(row.bottom() <= footer.top(), "the selected row {at}");
                assert!(footer.top() < palette.bottom(), "the footer {at}");
            } else {
                assert!(
                    footer.bottom() <= palette.bottom(),
                    "the footer ends at {:?} under the box's bottom {:?} {at}",
                    footer.bottom(),
                    palette.bottom()
                );
            }
            for index in 0..40 {
                if let Some(row) = shown_row(index, &mut cx) {
                    assert!(row.top() < footer.top(), "row {index} {at}");
                }
            }
            press("escape escape", &mut cx);
        }
    }
}

/// How many rows the box of the open palette has room for.
fn room(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> usize {
    window
        .read_with(cx, |this, cx| {
            crate::list::Fit::room(this.palette().unwrap().read(cx).palette())
        })
        .unwrap()
}

/// Shortens the window from the height where the open palette's box has room for one row down
/// to the shortest window, and asserts at each height that the box ends 8 above the window's
/// bottom, that the selected entry shows, and that the heading `heading` shows only with the
/// entry wholly under it. The entry is the row `under_heading` under the heading, and the row
/// `alone` without it. Returns whether the heading shows in the shortest window.
fn assert_the_heading_shows_only_with_room(
    window: &WindowHandle<RutaWindow>,
    [heading, under_heading, alone]: [&'static str; 3],
    at: &str,
    cx: &mut VisualTestContext,
) -> bool {
    let shortest = crate::look::MIN_WINDOW_HEIGHT;
    let mut height = 400.;
    let resize = |height: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(1100.), px(height)));
        cx.run_until_parked();
    };
    resize(height, cx);
    while room(window, cx) > 1 {
        height -= 2.;
        resize(height, cx);
    }
    loop {
        let at = format!("in a window {height} high {at}");
        let palette = bounds("palette-box", cx);
        let footer = bounds("palette-footer", cx);
        assert!(
            f32::from(palette.bottom()) <= height - 8. + 0.01,
            "the box ends at {:?} {at}",
            palette.bottom()
        );
        let shows_heading = cx.debug_bounds(heading).is_some();
        let entry = bounds(if shows_heading { under_heading } else { alone }, cx);
        assert!(entry.top() < footer.top(), "the entry {at}");
        if shows_heading {
            assert!(
                entry.bottom() <= footer.top(),
                "the entry under the heading {at}"
            );
            assert!(footer.bottom() <= palette.bottom(), "the footer {at}");
        }
        if height <= shortest {
            return shows_heading;
        }
        height = (height - 2.).max(shortest);
        resize(height, cx);
    }
}

#[gpui::test]
fn with_room_for_one_row_all_and_in_files_show_their_heading_only_where_it_ends_8_above_the_bottom(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("palette-box-one-row");
    testing::write(&folder, "a.txt", "needle\nneedle\n");
    let (window, mut cx) = open(&folder, cx);
    cx.simulate_resize(size(px(1100.), px(400.)));
    wait_for("the sidebar follows the folder", &mut cx, |cx| {
        super::sidebar::root(&window, cx).as_deref() == Some(folder.as_path())
    });
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        // At size 12 the heading and the entry end 10 above the shortest window's bottom, and
        // at size 16 even the entry alone would end lower than 8 above it.
        let in_the_shortest = font_size < 14.;
        cx.simulate_resize(size(px(1100.), px(400.)));
        press("cmd-shift-p", &mut cx);
        let all = ["palette-heading-0", "palette-row-1", "palette-row-1"];
        assert_eq!(
            assert_the_heading_shows_only_with_room(&window, all, &format!("in All {at}"), &mut cx),
            in_the_shortest,
            "the heading of All in the shortest window {at}"
        );
        press("escape", &mut cx);

        cx.simulate_resize(size(px(1100.), px(400.)));
        press("cmd-shift-f", &mut cx);
        cx.simulate_input("needle");
        wait_for("the search counts the lines", &mut cx, |cx| {
            window
                .read_with(cx, |this, cx| {
                    this.palette().unwrap().read(cx).palette().count()
                })
                .unwrap()
                .as_deref()
                == Some("2 in 1 file")
        });
        let in_files = ["search-in-files-name-0", "palette-row-1", "palette-row-0"];
        assert_eq!(
            assert_the_heading_shows_only_with_room(
                &window,
                in_files,
                &format!("in In files {at}"),
                &mut cx
            ),
            in_the_shortest,
            "the heading of In files in the shortest window {at}"
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn in_the_shortest_window_settings_shows_its_selected_row_under_the_note_that_no_setting_matches(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = open(&testing::folder("palette-box-shortest-no-match"), cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.simulate_resize(size(px(1100.), px(crate::look::MIN_WINDOW_HEIGHT)));
        cx.run_until_parked();
        let at = format!("at size {font_size}");
        press("cmd-,", &mut cx);
        cx.simulate_input("zzzz");
        cx.run_until_parked();
        let open_config = bounds("palette-row-0", &mut cx);
        let footer = bounds("palette-footer", &mut cx);
        assert!(
            open_config.bottom() <= footer.top(),
            "\"Open the config file\" ends at {:?} under the footer's top {:?} {at}",
            open_config.bottom(),
            footer.top()
        );
        press("escape", &mut cx);
    }
}
