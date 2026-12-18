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
fn a_click_beside_the_settings_sheet_closes_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-click-beside"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    let grid = bounds("grid", &mut cx);
    // The bottom left corner of the grid lies beside the sheet.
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
    assert!(!is_editing(&window, &mut cx));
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

/// Whether a row's text field is open in the sheet.
fn is_editing(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, cx| {
            this.settings_sheet().unwrap().read(cx).is_editing()
        })
        .unwrap()
}

#[gpui::test]
fn an_arrow_key_in_a_field_writes_it_and_moves_the_selection(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-arrow");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    assert!(is_editing(&window, &mut cx));
    cx.simulate_input("14");
    cx.simulate_keystrokes(&crate::test_keys("down"));
    assert!(!is_editing(&window, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::ThemeMode)
    );
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
}

#[gpui::test]
fn a_click_on_another_row_writes_the_open_field_and_acts_on_that_row(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-click");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    assert!(is_editing(&window, &mut cx));
    cx.simulate_input("14");
    click("setting-check-for-updates", 1, &mut cx);
    assert!(!is_editing(&window, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::CheckForUpdates)
    );
    wait_for("both values are written", &mut cx, |_| {
        std::fs::read_to_string(&path)
            .is_ok_and(|text| text == "check-for-updates = false\n[font]\nsize = 14\n")
    });
}

#[gpui::test]
fn a_click_on_a_switch_writes_it_and_keeps_the_problem_of_a_font_size_that_is_no_number(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-refused-switch");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    cx.simulate_input("big");
    click("setting-check-for-updates", 1, &mut cx);
    // The reload of the file draws the rows again, and the problem stays.
    wait_for("the check for updates turns off", &mut cx, |cx| {
        cx.update(|_, cx| !settings::config(cx).check_for_updates)
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "check-for-updates = false\n"
    );
    assert_eq!(
        problem_of(Setting::FontSize, &window, &mut cx).as_deref(),
        Some("font.size must be a number, not big")
    );
}

#[gpui::test]
fn a_click_beside_the_open_field_in_its_row_writes_it_and_leaves_no_field_open(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-field-own-row");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    cx.simulate_input("14");
    click("setting-label-font.size", 1, &mut cx);
    assert!(!is_editing(&window, &mut cx));
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
    assert!(!is_editing(&window, &mut cx));
}

#[gpui::test]
fn a_double_click_on_the_label_of_a_text_row_opens_its_field_with_the_value_selected(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-label-double-click");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    click("setting-label-font.size", 2, &mut cx);
    assert!(is_editing(&window, &mut cx));
    // The typed text replaces the selected value.
    cx.simulate_input("14");
    click("setting-label-font.size", 1, &mut cx);
    assert!(!is_editing(&window, &mut cx));
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
}

#[gpui::test]
fn a_double_or_triple_click_on_the_value_of_a_text_row_opens_its_field_with_the_whole_value_selected(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-value-double-click");
    let text = "editor = \"code --wait file\"\n";
    let (window, mut cx, path) = open_with_config(&folder, text, cx);
    for (count, editor) in [(2, "nano"), (3, "vim")] {
        std::fs::write(&path, text).unwrap();
        wait_for("the editor of the file", &mut cx, |cx| {
            cx.update(|_, cx| settings::config(cx).editor.as_deref() == Some("code --wait file"))
        });
        cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
        let at = end_of_the_editors_value(&mut cx);
        click_at(at, count, &mut cx);
        assert!(is_editing(&window, &mut cx));
        // The typed text replaces what is selected.
        cx.simulate_input(editor);
        cx.simulate_keystrokes(&crate::test_keys("enter escape"));
        wait_for("the editor is written", &mut cx, |_| {
            std::fs::read_to_string(&path)
                .is_ok_and(|text| text == format!("editor = \"{editor}\"\n"))
        });
    }
}

#[gpui::test]
fn a_double_click_inside_an_open_field_selects_a_word(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-double-click");
    let text = "editor = \"code --wait file\"\n";
    let (_, mut cx, path) = open_with_config(&folder, text, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    // A click on the value opened the field, and a later double click is in the field.
    let at = end_of_the_editors_value(&mut cx);
    click_at(at, 1, &mut cx);
    click_at(at, 2, &mut cx);
    cx.simulate_input("here");
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the editor is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "editor = \"code --wait here\"\n")
    });
}

/// A place on the last word of the editor's value, which ends at the right end of its row.
fn end_of_the_editors_value(cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
    let value = bounds("setting-value-editor", cx);
    gpui::point(value.right() - px(8.), value.center().y)
}

#[gpui::test]
fn an_edit_of_the_files_font_size_ends_the_problem_of_the_text_the_sheet_refused(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-refused-file-edit");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    let refuse = |cx: &mut VisualTestContext| {
        cx.simulate_input("big");
        cx.simulate_keystrokes(&crate::test_keys("enter"));
        assert_eq!(
            problem_of(Setting::FontSize, &window, cx).as_deref(),
            Some("font.size must be a number, not big")
        );
    };
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    refuse(&mut cx);
    std::fs::write(&path, "[font]\nsize = 100\n").unwrap();
    wait_for("the config check refuses the file", &mut cx, |cx| {
        cx.update(|_, cx| !settings::problems(cx).is_empty())
    });
    assert_eq!(
        problem_of(Setting::FontSize, &window, &mut cx).as_deref(),
        Some("font.size must be from 6 to 72, not 100")
    );

    cx.simulate_keystrokes(&crate::test_keys("enter"));
    refuse(&mut cx);
    std::fs::write(&path, "[font]\nsize = 14\n").unwrap();
    wait_for("the new font size", &mut cx, |cx| {
        cx.update(|_, cx| look::font_size(cx))
            .total_cmp(&14.)
            .is_eq()
    });
    assert_eq!(problem_of(Setting::FontSize, &window, &mut cx), None);
}

#[gpui::test]
fn a_click_inside_the_open_field_places_the_cursor_and_keeps_it_open(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-inside");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    cx.simulate_input("4");
    let field = bounds("setting-field", &mut cx);
    // The text is at the field's right end, so a click at the left end puts the cursor before it.
    click_at(
        gpui::point(field.left() + px(2.), field.center().y),
        1,
        &mut cx,
    );
    assert!(is_editing(&window, &mut cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");

    cx.simulate_input("1");
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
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

    /// The part of the focused terminal left of the sheet, which runs from 160 to 740 in the
    /// grid's middle, clear of the sheet's shadows.
    const BESIDE_SHEET: (Range<f32>, Range<f32>) = (14.0..100.0, 44.0..470.0);

    /// A window without the sidebar, 900 by 480 logical pixels, in dark mode if `dark` holds.
    fn window_in(name: &str, dark: bool) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
        let (mut cx, window) = open_headless(
            &testing::folder(name),
            size(px(900.), px(480.)),
            RutaWindow::without_sidebar,
        );
        follow_appearance(&mut cx, window, appearance(dark));
        (cx, window)
    }

    /// Opens "Choose theme" in the place of the open sheet, on the list of the appearance that
    /// shows. "Theme for light" is the fourth row and "Theme for dark" the fifth.
    fn choose_theme_in_place(
        cx: &mut HeadlessAppContext,
        window: WindowHandle<RutaWindow>,
        dark: bool,
    ) {
        for _ in 0..if dark { 4 } else { 3 } {
            dispatch(cx, window, crate::actions::SelectNext);
        }
        dispatch(cx, window, crate::actions::Confirm);
    }

    /// Prints a row of red blocks in the focused terminal, and checks that neither the settings
    /// sheet nor "Choose theme" in its place changes them or the terminal's background beside it.
    fn the_terminal_beside_keeps_its_colors(name: &str, theme: &Theme, dark: bool) {
        let (mut cx, window) = window_in(name, dark);
        print(
            &mut cx,
            window,
            &format!("\x1b[2J\x1b[H\x1b[31m{}\x1b[0m", "█".repeat(40)),
        );
        let pixels = |image: &RgbaImage| {
            let (xs, ys) = BESIDE_SHEET;
            [theme.ansi[1], theme.terminal_background]
                .map(|color| count(image, xs.clone(), ys.clone(), is(color)))
        };
        let before = pixels(&screenshot(&mut cx, window));
        assert!(before.iter().all(|&pixels| pixels > 0), "{before:?}");

        dispatch(&mut cx, window, crate::actions::Settings);
        let settings = screenshot(&mut cx, window);
        dump(&settings, name);
        assert_eq!(pixels(&settings), before, "beside the settings sheet");

        choose_theme_in_place(&mut cx, window, dark);
        let picker = screenshot(&mut cx, window);
        dump(&picker, &format!("{name}-choose-theme"));
        assert_ne!(picker, settings, "choose theme is open");
        assert_eq!(pixels(&picker), before, "beside choose theme");
    }

    #[test]
    fn a_terminal_beside_the_settings_sheet_and_choose_theme_keeps_its_colors_in_light_mode() {
        the_terminal_beside_keeps_its_colors("shot-settings-light", &Theme::light(), false);
    }

    #[test]
    fn a_terminal_beside_the_settings_sheet_and_choose_theme_keeps_its_colors_in_dark_mode() {
        the_terminal_beside_keeps_its_colors("shot-settings-dark", &Theme::dark(), true);
    }

    #[test]
    fn the_settings_sheet_and_choose_theme_in_its_place_have_the_palettes_colors_in_dark_mode() {
        let (mut cx, window) = window_in("shot-settings-box", true);
        let check = |image: &RgbaImage, at: &str| {
            // The strip at the sheet's left edge, under its corner and beside the query.
            let box_color = Rgb {
                r: 0x2c,
                g: 0x2c,
                b: 0x2e,
            };
            assert!(
                area_is(image, 165.0..172.0, 80.0..100.0, box_color),
                "{at}: the box"
            );
            // The pill at the right end of the query line and the selected row are 6 % of the
            // text color over the box.
            let fill = gpui::rgb(0x0037_3739);
            assert!(
                area_has(image, 640.0..728.0, 76.0..110.0, near(fill)),
                "{at}: the pill"
            );
            assert!(
                area_has(image, 166.0..734.0, 116.0..330.0, near(fill)),
                "{at}: the selected row"
            );
        };
        dispatch(&mut cx, window, crate::actions::Settings);
        check(&screenshot(&mut cx, window), "settings");

        choose_theme_in_place(&mut cx, window, true);
        check(&screenshot(&mut cx, window), "choose theme");
    }

    #[test]
    fn a_text_rows_field_shows_its_selected_value_at_the_right_end_of_the_row() {
        let (mut cx, window) = window_in("shot-settings-field", false);
        dispatch(&mut cx, window, crate::actions::Settings);
        dispatch(&mut cx, window, crate::actions::SelectNext);
        dispatch(&mut cx, window, crate::actions::Confirm);
        let image = screenshot(&mut cx, window);
        dump(&image, "settings-field");
        // The field of "Font size" holds "12" in the selected row, whose label and value have
        // the text color. The sheet runs from 160 to 740 in the grid's middle, and a row's text
        // ends 4 and 8 pixels inside its right edge, at 728. The rows lie from 120 to 340,
        // between the pills that have the selected row's background too.
        let theme = Theme::light();
        let fill = look::selection(&theme, theme.box_background);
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
            (718.0..=728.0).contains(&right),
            "the value in the field ends at {right}, at the row's right end"
        );
    }
}

#[gpui::test]
fn a_click_on_the_sidebars_switch_writes_the_open_field(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-field-switch");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    // GPUI tells a view that the keyboard left it only while its window is active.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    assert!(is_editing(&window, &mut cx));
    cx.simulate_input("14");
    click("sidebar-segment-changes", 1, &mut cx);
    assert!(!is_editing(&window, &mut cx));
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
}
