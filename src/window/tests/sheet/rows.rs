//! The sheet's rows (`docs/design.md`, Look and Mouse): the file's name and folder in the
//! middle of the top row with "Close" alone at its right, and the other actions as pills in a
//! row under the body.

use gpui::{Bounds, FontWeight, TestAppContext};

use super::super::toolbar::app_with_real_text;
use super::*;
use crate::look::CORNER_BUTTON_INSET;

/// A window of 1600 by 800 logical pixels with the sidebar hidden, showing `path`, the one
/// file of a repo, in the preview.
fn preview_of(
    name: &str,
    path: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx, _) = window_with_file(name, path, b"a\n", size(px(1600.), px(800.)), cx);
    (window, cx)
}

#[test]
fn the_name_is_in_the_middle_of_the_top_row_and_close_ends_at_the_corner_pills_inset() {
    let mut app = app_with_real_text();
    let (_, mut cx) = preview_of("rows-middle", "docs/a.txt", &mut app);
    let (sheet, row) = (sheet(&mut cx), bounds("preview-title-row", &mut cx));
    assert_eq!(row.top(), sheet.top());
    assert_eq!(f32::from(row.size.height), 44.);
    let title = bounds("preview-title", &mut cx);
    assert!(
        f32::from(title.center().x - row.center().x).abs() < 1.,
        "{title:?} in {row:?}"
    );
    let close = bounds("preview-Close", &mut cx);
    assert_eq!(f32::from(row.right() - close.right()), CORNER_BUTTON_INSET);
}

#[test]
fn close_is_as_far_from_the_sheets_top_as_the_actions_are_from_its_bottom() {
    let mut app = app_with_real_text();
    let (_, mut cx) = preview_of("rows-bars", "a.txt", &mut app);
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.run_until_parked();
        let sheet = sheet(&mut cx);
        let close = bounds("preview-Close", &mut cx);
        let (_, action) = pills(&mut cx)[0];
        let above = f32::from(close.top() - sheet.top());
        let below = f32::from(sheet.bottom() - action.bottom());
        // GPUI snaps each edge to a device pixel, half a point here, so the two spaces of
        // 8.25 may round to 8 and 8.5.
        assert!(
            (above - below).abs() <= 0.5,
            "at a change of {change}: {above} above Close, {below} under the actions"
        );
    }
}

#[gpui::test]
fn the_body_lies_12_pixels_from_the_sheets_sides_between_the_two_rows(cx: &mut TestAppContext) {
    let (_, mut cx) = preview_of("rows-body", "a.txt", cx);
    let (sheet, body) = (sheet(&mut cx), bounds("preview-body", &mut cx));
    assert_eq!(f32::from(body.left() - sheet.left()), 12.);
    assert_eq!(f32::from(sheet.right() - body.right()), 12.);
    assert_eq!(body.top(), bounds("preview-title-row", &mut cx).bottom());
    assert_eq!(body.bottom(), bounds("preview-actions", &mut cx).top());
}

#[test]
fn a_folder_longer_than_the_row_is_cut_short_and_close_stays_inside_the_sheet() {
    let mut app = app_with_real_text();
    let segment = "a-folder-with-a-name-long-enough-to-matter";
    let folder = [segment; 4].join("/");
    let (_, mut cx) = preview_of("rows-long-folder", &format!("{folder}/a.txt"), &mut app);
    let (sheet, row) = (sheet(&mut cx), bounds("preview-title-row", &mut cx));
    let shown = bounds("preview-folder", &mut cx);
    let full = cx.update(|window, cx| look::text_width(&folder, FontWeight::NORMAL, window, cx));
    assert!(f32::from(shown.size.width) < full, "{shown:?}");
    let close = bounds("preview-Close", &mut cx);
    assert!(shown.right() <= close.left(), "{shown:?} {close:?}");
    assert_eq!(f32::from(row.right() - close.right()), CORNER_BUTTON_INSET);
    assert!(close.right() <= sheet.right() && close.left() >= sheet.left());
    let name = bounds("preview-name", &mut cx);
    let full = cx.update(|window, cx| look::text_width("a.txt", FontWeight::MEDIUM, window, cx));
    assert!(f32::from(name.size.width) >= full.floor(), "{name:?}");
    assert!(
        name.left() >= row.left() + px(CORNER_BUTTON_INSET),
        "{name:?}"
    );
}

#[gpui::test]
fn close_is_as_far_from_the_right_edge_in_the_preview_as_in_the_settings_sheet(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = preview_of("rows-close-place", "a.txt", cx);
    let in_preview = sheet(&mut cx).right() - bounds("preview-Close", &mut cx).right();
    click("preview-Close", 1, &mut cx);
    press("cmd-,", &mut cx);
    let in_settings =
        bounds("settings-sheet", &mut cx).right() - bounds("settings-close", &mut cx).right();
    assert_eq!(in_preview, in_settings);
}

/// The bounds of the actions that the preview shows, by their debug selectors.
fn pills(cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    cx.run_until_parked();
    [
        "preview-Copy path",
        "preview-Open in editor",
        "preview-Source",
        "preview-Rendered",
    ]
    .into_iter()
    .filter_map(|selector| cx.debug_bounds(selector).map(|bounds| (selector, bounds)))
    .collect()
}

/// Checks that `pills` lie side by side in the row of actions, which is 44 pixels high, under
/// the body and in the middle of the sheet.
fn lie_under_the_body_in_the_middle(pills: &[(&str, Bounds<Pixels>)], cx: &mut VisualTestContext) {
    let (sheet, body) = (sheet(cx), bounds("preview-body", cx));
    let row = bounds("preview-actions", cx);
    assert_eq!(f32::from(row.size.height), 44.);
    assert!(row.top() >= body.bottom() && row.bottom() <= sheet.bottom());
    for (selector, pill) in pills {
        assert!(
            pill.top() >= row.top() && pill.bottom() <= row.bottom(),
            "{selector}: {pill:?} in {row:?}"
        );
    }
    let (first, last) = (pills[0].1, pills[pills.len() - 1].1);
    let middle = (first.left() + last.right()) / 2.;
    assert!(f32::from(middle - sheet.center().x).abs() < 1., "{pills:?}");
}

/// For each pill in `cx`, its width less the width of its label and its padding of 10 pixels
/// at each side: what its key adds, or about zero without one.
fn key_widths(cx: &mut VisualTestContext) -> Vec<(&'static str, f32)> {
    pills(cx)
        .into_iter()
        .map(|(selector, pill)| {
            let label = selector.trim_start_matches("preview-");
            let without_key = cx.update(|window, cx| {
                look::Button::new(look::ButtonWeight::Gray, label).width(window, cx)
            });
            (selector, f32::from(pill.size.width) - without_key)
        })
        .collect()
}

#[test]
fn the_pills_show_their_keys_on_a_sheet_wide_enough_for_them() {
    let mut app = app_with_real_text();
    let (_, mut cx) = preview_of("rows-keys", "a.txt", &mut app);
    for (selector, key) in key_widths(&mut cx) {
        assert!(key > 10., "{selector}: {key}");
    }
}

#[test]
fn on_a_sheet_too_narrow_for_the_keys_every_pill_drops_its_key_and_stays_inside_the_body() {
    let mut app = app_with_real_text();
    let (_, mut cx, _) = window_with_file(
        "rows-no-keys",
        "a.txt",
        b"a\n",
        size(px(320.), px(800.)),
        &mut app,
    );
    for (selector, key) in key_widths(&mut cx) {
        assert!(key.abs() < 2., "{selector}: {key}");
    }
    let body = bounds("preview-body", &mut cx);
    for (selector, pill) in pills(&mut cx) {
        assert!(
            pill.left() >= body.left() && pill.right() <= body.right(),
            "{selector}: {pill:?} in {body:?}"
        );
    }
}

#[gpui::test]
fn a_markdown_file_has_three_pills_under_the_body_and_a_text_file_two(cx: &mut TestAppContext) {
    let repo = testing::repo("rows-pills", &[("a.md", "# A\n"), ("b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.md", "b.txt"]
    });
    press("cmd-shift-e enter", &mut cx);
    wait_for("the Markdown loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Markdown { .. }))
    });
    let markdown = pills(&mut cx);
    let selectors: Vec<&str> = markdown.iter().map(|(selector, _)| *selector).collect();
    assert_eq!(
        selectors,
        [
            "preview-Copy path",
            "preview-Open in editor",
            "preview-Source"
        ]
    );
    lie_under_the_body_in_the_middle(&markdown, &mut cx);

    press("escape down enter", &mut cx);
    wait_for("the text loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Text { .. }))
    });
    let text = pills(&mut cx);
    let selectors: Vec<&str> = text.iter().map(|(selector, _)| *selector).collect();
    assert_eq!(selectors, ["preview-Copy path", "preview-Open in editor"]);
    lie_under_the_body_in_the_middle(&text, &mut cx);
}

/// A window of 1600 by 800 logical pixels in a repo with a folder and a Markdown file, whose
/// sidebar lists `dir` and `a.md`.
fn window_with_markdown(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(name, &[("a.md", "# A\n"), ("dir/x.txt", "x\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["dir", "a.md"]
    });
    (window, cx, repo)
}

/// Opens the preview of `a.md` with a double click, which gives the preview the keyboard.
fn open_markdown(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    click("sidebar-entry-1", 2, cx);
    wait_for("the Markdown loads", cx, |cx| {
        matches!(preview(window, cx), Some(Preview::Markdown { .. }))
    });
    assert!(preview_has_keyboard(window, cx));
}

/// Clicks the folder above `a.md`, which gives the sidebar the keyboard and leaves the preview
/// open.
fn give_the_sidebar_the_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    click("sidebar-entry-0", 1, cx);
    assert!(preview(window, cx).is_some());
    assert!(sidebar_has_keyboard(window, cx));
}

/// The text on the clipboard.
fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui::test]
fn a_click_on_copy_path_copies_the_previewed_file_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, repo) = window_with_markdown("rows-copy", cx);
    let path = repo.join("a.md").display().to_string();
    open_markdown(&window, &mut cx);
    click("preview-Copy path", 1, &mut cx);
    assert_eq!(clipboard(&mut cx), Some(path.clone()));
    assert!(preview_has_keyboard(&window, &mut cx));

    give_the_sidebar_the_keyboard(&window, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    click("preview-Copy path", 1, &mut cx);
    assert_eq!(clipboard(&mut cx), Some(path));
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

/// Whether the preview shows the source of its Markdown file.
fn shows_source(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).source_text(cx).is_some())
        })
        .unwrap()
}

#[gpui::test]
fn a_click_on_the_switch_switches_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _) = window_with_markdown("rows-switch", cx);
    open_markdown(&window, &mut cx);
    click("preview-Source", 1, &mut cx);
    cx.run_until_parked();
    assert!(shows_source(&window, &mut cx));

    give_the_sidebar_the_keyboard(&window, &mut cx);
    click("preview-Rendered", 1, &mut cx);
    cx.run_until_parked();
    assert!(!shows_source(&window, &mut cx));
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

/// The number of terminals in the grid.
fn terminals(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> usize {
    window
        .read_with(cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap()
}

#[gpui::test]
fn a_click_on_open_in_editor_opens_the_previewed_file_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, repo) = window_with_markdown("rows-editor", cx);
    let editor = "sh -c 'basename \"$1\" >> opened' editor";
    apply_config_with(|config| config.editor = Some(editor.into()), &mut cx);
    let opened = |times: usize| {
        std::fs::read_to_string(repo.join("opened"))
            .is_ok_and(|text| text == "a.md\n".repeat(times))
    };
    open_markdown(&window, &mut cx);
    click("preview-Open in editor", 1, &mut cx);
    assert_eq!(terminals(&window, &mut cx), 2);
    wait_for("the editor command runs", &mut cx, |_| opened(1));

    open_markdown(&window, &mut cx);
    give_the_sidebar_the_keyboard(&window, &mut cx);
    click("preview-Open in editor", 1, &mut cx);
    assert_eq!(terminals(&window, &mut cx), 3);
    wait_for("the editor command runs again", &mut cx, |_| opened(2));
}

/// Screenshots of the pills, in the window of 720 by 360 logical pixels with the sidebar. The
/// sheet spans x = 288 to 689 and y = 68 to 329.
mod screenshots {
    use super::*;
    use crate::actions::{OpenEntry, ShowFileTree};
    use crate::colors::Theme;

    /// The row of actions under the body, inside the sheet.
    const ACTIONS: (Range<f32>, Range<f32>) = (300.0..680.0, 290.0..329.0);
    /// The right end of the top row, where "Close" is.
    const CLOSE: (Range<f32>, Range<f32>) = (560.0..689.0, 68.0..110.0);

    /// Opens the preview of a text file, and checks that each button has the background of a
    /// selected entry on the sheet: 6 % of the text color over the focused terminal's
    /// background, within a step of rounding of the blend.
    fn buttons_have_the_background_of_a_selected_entry(name: &str, theme: &Theme, dark: bool) {
        let repo = testing::repo(name, &[("a.txt", "a\n")]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        follow_appearance(&mut cx, window, appearance(dark));
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        let fill = look::text_mix(theme, 0.06);
        assert_ne!(rgb(fill), theme.terminal_background);
        // Two buttons of at least 20 by 20 pixels, and the button "Close".
        let area = 20. * 20. * SCALE * SCALE;
        let (xs, ys) = ACTIONS;
        assert!(count(&image, xs, ys, near(fill.to_rgb())) > 2 * area as usize);
        let (xs, ys) = CLOSE;
        assert!(count(&image, xs, ys, near(fill.to_rgb())) > area as usize);
    }

    #[test]
    fn a_button_has_the_background_of_a_selected_entry_in_light_mode() {
        buttons_have_the_background_of_a_selected_entry("shot-pills-light", &Theme::light(), false);
    }

    #[test]
    fn a_button_has_the_background_of_a_selected_entry_in_dark_mode() {
        buttons_have_the_background_of_a_selected_entry("shot-pills-dark", &Theme::dark(), true);
    }
}
