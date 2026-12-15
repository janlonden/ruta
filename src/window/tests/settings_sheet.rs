//! The settings sheet over the grid: how it opens and closes, and the changes it writes into the
//! config file.

use gpui::TestAppContext;

use super::*;
use crate::settings_sheet::{Row, Setting};

fn sheet_is_open(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, _| this.settings_sheet().is_some())
        .unwrap()
}

/// The selected row of the open sheet.
fn selected_row(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Row {
    window
        .read_with(cx, |this, cx| {
            this.settings_sheet().unwrap().read(cx).sheet().selected()
        })
        .unwrap()
}

/// The problem that the open sheet shows next to the row of `setting`.
fn problem_of(
    setting: Setting,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            let view = this.settings_sheet().unwrap().read(cx);
            view.problem(setting).map(str::to_string)
        })
        .unwrap()
}

/// A window whose config file is `text` at `folder/ruta/config.toml`, which the app watches as
/// it watches the real one, so a write by the sheet reloads it.
fn open_with_config(
    folder: &Path,
    text: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let path = folder.join("ruta").join("config.toml");
    testing::write(folder, "ruta/config.toml", text);
    let (window, mut cx) = open(folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();
    (window, cx, path)
}

/// Opens the sheet, finds the row of `query` and presses Enter on it.
fn enter_on(query: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    type_line(query, cx);
}

#[gpui::test]
fn cmd_comma_opens_the_settings_sheet_and_escape_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-key"), cx);
    let id = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    assert!(sheet_is_open(&window, &mut cx));
    assert!(!has_keyboard(&window, id, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::FontFamily)
    );

    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!sheet_is_open(&window, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn the_palette_opens_the_settings_sheet(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-palette"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("settings", &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert!(sheet_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_on_the_veil_closes_the_settings_sheet(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-veil"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    let grid = bounds("grid", &mut cx);
    // The bottom left corner of the grid lies beside the sheet, on the veil.
    click_at(
        gpui::point(grid.left() + px(10.), grid.bottom() - px(10.)),
        1,
        &mut cx,
    );
    assert!(!sheet_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_on_a_minimized_terminal_closes_the_settings_sheet_and_gives_the_terminal_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("settings-restore"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let restored = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m cmd-,"));
    assert!(sheet_is_open(&window, &mut cx));

    let entry = cx.debug_bounds("minimized-0").unwrap();
    cx.simulate_click(entry.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!sheet_is_open(&window, &mut cx));
    assert_eq!(focused(&window, &mut cx), restored);
    assert!(has_keyboard(&window, restored, &mut cx));
}

#[gpui::test]
fn a_font_size_typed_in_the_sheet_is_written_and_resizes_the_text(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-font-size");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    enter_on("font size", &mut cx);
    // The field opens with the size selected, so typing replaces it.
    type_line("14", &mut cx);
    wait_for("the new font size", &mut cx, |cx| {
        cx.update(|_, cx| look::font_size(cx))
            .total_cmp(&14.)
            .is_eq()
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font]\nsize = 14\n"
    );
    // The sheet stays open on the row, and the keyboard is back in its query.
    assert!(sheet_is_open(&window, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::FontSize)
    );
    let editing = window
        .read_with(&cx, |this, cx| {
            this.settings_sheet().unwrap().read(cx).is_editing()
        })
        .unwrap();
    assert!(!editing);
}

#[gpui::test]
fn a_change_in_the_sheet_keeps_the_comments_of_the_file(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-comment");
    let text = "# my settings\ncheck-for-updates = true # for now\n\n[font]\nsize = 13\n";
    let (_, mut cx, path) = open_with_config(&folder, text, cx);
    enter_on("check for", &mut cx);
    wait_for("the check for updates turns off", &mut cx, |cx| {
        cx.update(|_, cx| !settings::config(cx).check_for_updates)
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# my settings\ncheck-for-updates = false # for now\n\n[font]\nsize = 13\n"
    );
}

#[gpui::test]
fn a_value_that_the_config_check_refuses_shows_its_problem_next_to_its_field(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-refused");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    enter_on("font size", &mut cx);
    type_line("100", &mut cx);
    wait_for("the problem", &mut cx, |cx| {
        problem_of(Setting::FontSize, &window, cx).is_some()
    });
    assert_eq!(
        problem_of(Setting::FontSize, &window, &mut cx).as_deref(),
        Some("font.size must be from 6 to 72, not 100")
    );
    assert_eq!(problem_of(Setting::FontFamily, &window, &mut cx), None);
    // The last good settings stay.
    assert!(
        cx.update(|_, cx| look::font_size(cx))
            .total_cmp(&12.)
            .is_eq()
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font]\nsize = 100\n"
    );
}

#[gpui::test]
fn a_value_of_the_wrong_type_in_the_file_shows_its_problem_next_to_its_field(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-wrong-type");
    let text = "theme-mode = \"night\"\ncheck-for-updates = \"no\"\n[font]\nsize = \"big\"\n";
    let (window, mut cx, _) = open_with_config(&folder, text, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    assert_eq!(
        problem_of(Setting::ThemeMode, &window, &mut cx).as_deref(),
        Some("theme-mode must be system, light or dark, not night")
    );
    assert_eq!(
        problem_of(Setting::FontSize, &window, &mut cx).as_deref(),
        Some("font.size must be a number, not big")
    );
    assert_eq!(
        problem_of(Setting::CheckForUpdates, &window, &mut cx).as_deref(),
        Some("check-for-updates must be true or false, not no")
    );
}

#[gpui::test]
fn a_font_size_that_is_no_number_shows_why_and_writes_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-no-number");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    enter_on("font size", &mut cx);
    type_line("big", &mut cx);
    assert_eq!(
        problem_of(Setting::FontSize, &window, &mut cx).as_deref(),
        Some("font.size must be a number, not big")
    );
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

#[gpui::test]
fn escape_in_a_field_closes_it_without_a_write_and_leaves_the_sheet_open(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-escape");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    enter_on("editor", &mut cx);
    cx.simulate_input("nano");
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(sheet_is_open(&window, &mut cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

#[gpui::test]
fn enter_on_an_unchanged_text_with_a_space_at_an_end_writes_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-unchanged-space");
    let text = "editor = \"vim \"\n\n[font]\nfamily = \" Menlo\"\n";
    let (_, mut cx, path) = open_with_config(&folder, text, cx);
    // The sheet opens on the font's row, so an empty query keeps it.
    for query in ["editor", ""] {
        enter_on(query, &mut cx);
        cx.simulate_keystrokes(&crate::test_keys("enter"));
        cx.simulate_keystrokes(&crate::test_keys("escape"));
    }
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[gpui::test]
fn the_last_row_of_the_sheet_opens_the_config_file(cx: &mut TestAppContext) {
    let scratch = testing::folder("settings-open-config");
    let folder = scratch.join("ruta");
    let (window, mut cx) = open(&scratch, cx);
    cx.update(|_, cx| settings::set_config_path(folder.join("config.toml"), cx));
    let editor = "sh -c 'basename \"$1\" > opened' editor";
    apply_config_with(|config| config.editor = Some(editor.into()), &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    // Up from the first row wraps around to the last.
    cx.simulate_keystrokes(&crate::test_keys("up"));
    assert_eq!(selected_row(&window, &mut cx), Row::OpenConfig);
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    assert!(!sheet_is_open(&window, &mut cx));
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(folder.join("opened")).is_ok_and(|text| text == "config.toml\n")
    });
}

#[gpui::test]
fn a_click_on_a_row_acts_on_it_as_enter_does(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-click");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    click("setting-theme-mode", 1, &mut cx);
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::ThemeMode)
    );
    wait_for("the appearance is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "theme-mode = \"light\"\n")
    });
}

#[gpui::test]
fn the_longest_explanation_ends_above_the_pill_that_opens_the_config_file(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("settings-explanation"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    cx.simulate_input("notify");
    let explanation = bounds("settings-explanation", &mut cx);
    let pill = bounds("settings-open-config", &mut cx);
    assert!(
        explanation.bottom() <= pill.top(),
        "{explanation:?} ends above {pill:?}"
    );
}

#[test]
fn the_settings_sheet_keeps_its_height_as_the_selection_moves_to_a_longer_explanation() {
    let mut app = super::toolbar::app_with_real_text();
    let (_window, mut cx) = open(&testing::folder("settings-height"), &mut app);
    // Wide enough for the sheet at both sizes, so no explanation wraps onto a fourth line.
    cx.simulate_resize(size(px(1600.), px(900.)));
    for font_size in [12., 16.] {
        change_config(&format!("[font]\nsize = {font_size}"), &mut cx);
        press("cmd-,", &mut cx);
        let with_font = bounds("settings-sheet", &mut cx);
        let font_explanation = bounds("settings-explanation", &mut cx);
        // From "Font" to "Theme for light", whose explanation has two lines under its key.
        press("down down down", &mut cx);
        let with_theme = bounds("settings-sheet", &mut cx);
        let theme_explanation = bounds("settings-explanation", &mut cx);
        assert!(
            theme_explanation.size.height > font_explanation.size.height,
            "the explanation of the theme has more lines at size {font_size}"
        );
        assert_eq!(
            with_theme.bottom(),
            with_font.bottom(),
            "the sheet keeps its height at size {font_size}"
        );
        press("escape", &mut cx);
    }
}

/// The screenshot window has the light theme.
mod screenshots {
    use super::*;
    use crate::colors::Theme;

    #[test]
    fn the_settings_sheet_is_painted_on_the_focused_terminals_background_over_a_veil() {
        let (mut cx, window) = open_headless(
            &testing::folder("shot-settings"),
            size(px(900.), px(480.)),
            RutaWindow::without_sidebar,
        );
        dispatch(&mut cx, window, crate::actions::Settings);
        let image = screenshot(&mut cx, window);
        dump(&image, "settings");
        let background = Theme::light().terminal_background;
        // The sheet is 580 pixels wide in the middle of the grid, 28 pixels under its top. The
        // strip at its left edge, under its corner and beside the query, has the focused
        // terminal's background, and the veil beside it dims the terminal under it. The strip
        // ends before the query, which starts 14 pixels inside the sheet.
        assert!(area_is(&image, 165.0..172.0, 80.0..100.0, background));
        assert!(!area_has(&image, 800.0..820.0, 80.0..100.0, is(background)));
    }

    #[test]
    fn a_text_rows_field_shows_its_selected_value_at_the_right_end_of_the_row() {
        let (mut cx, window) = open_headless(
            &testing::folder("shot-settings-field"),
            size(px(900.), px(480.)),
            RutaWindow::without_sidebar,
        );
        dispatch(&mut cx, window, crate::actions::Settings);
        dispatch(&mut cx, window, crate::actions::SelectNext);
        dispatch(&mut cx, window, crate::actions::Confirm);
        let image = screenshot(&mut cx, window);
        dump(&image, "settings-field");
        // The field of "Font size" holds "12" in the selected row, whose label and value have
        // the text color. The sheet runs from 160 to 740 in the grid's middle, and a row's text
        // ends 6 and 8 pixels inside its right edge, at 726. The rows lie from 120 to 340,
        // between the pills that have the selected row's background too.
        let theme = Theme::light();
        let fill = look::selection(&theme, theme.terminal_background);
        let (_, ys) = extent_where(&image, 160.0..740.0, 120.0..340.0, near(fill.into()));
        let ys = ys.start as f32 / SCALE..ys.end as f32 / SCALE;
        let (xs, _) = extent_where(
            &image,
            160.0..740.0,
            ys,
            near(look::hsla(theme.foreground).into()),
        );
        let right = xs.end as f32 / SCALE;
        assert!(
            (716.0..=726.0).contains(&right),
            "the value in the field ends at {right}, at the row's right end"
        );
    }
}
