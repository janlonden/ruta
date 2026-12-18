//! The scope Settings of the command palette: how it opens and closes, the controls in its
//! rows, and the changes it writes into the config file, from `docs/design.md`, section
//! "Settings".

use gpui::{Bounds, FontWeight, TestAppContext};

use super::system::{SIZES, assert_near};
use super::*;
use crate::settings_scope::{Row, Setting, SettingsScope};

/// The selected row of the open palette's settings.
fn selected_row(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Row {
    selected_setting(window, cx).unwrap()
}

/// The problem that the open palette shows under the row of `setting`.
fn problem_of(
    setting: Setting,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            let view = this.palette().unwrap().read(cx);
            view.problem(setting).map(str::to_string)
        })
        .unwrap()
}

/// A window whose config file is `text` at `folder/ruta/config.toml`, which the app watches as
/// it watches the real one, so a write by the palette reloads it.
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

/// Opens the palette on Settings, finds the row of `query` and presses Enter on it.
fn enter_on(query: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    type_line(query, cx);
}

#[gpui::test]
fn cmd_comma_opens_the_palette_on_settings_and_escape_gives_the_keyboard_back(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("settings-key"), cx);
    let id = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    assert!(settings_are_open(&window, &mut cx));
    assert!(!has_keyboard(&window, id, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::FontFamily)
    );

    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!settings_are_open(&window, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn the_command_settings_opens_the_palette_on_settings(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-palette"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    assert!(!settings_are_open(&window, &mut cx));
    type_line("settings", &mut cx);
    assert!(settings_are_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_beside_the_palette_on_settings_closes_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-click-beside"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    let grid = bounds("grid", &mut cx);
    // The bottom left corner of the grid lies beside the palette.
    click_at(
        gpui::point(grid.left() + px(10.), grid.bottom() - px(10.)),
        1,
        &mut cx,
    );
    assert!(!settings_are_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_on_a_minimized_terminal_closes_the_palette_on_settings(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("settings-restore"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t cmd-m cmd-,"));
    assert!(settings_are_open(&window, &mut cx));

    let entry = cx.debug_bounds("minimized-0").unwrap();
    cx.simulate_click(entry.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!settings_are_open(&window, &mut cx));
}

#[gpui::test]
fn a_font_size_typed_in_its_row_is_written_and_resizes_the_text(cx: &mut TestAppContext) {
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
    // The palette stays open on the row, and the keyboard is back in its query.
    assert!(settings_are_open(&window, &mut cx));
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::FontSize)
    );
    assert!(!is_editing(&window, &mut cx));
}

#[gpui::test]
fn a_change_in_the_settings_keeps_the_comments_of_the_file(cx: &mut TestAppContext) {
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
fn escape_in_a_field_closes_it_without_a_write_and_leaves_the_palette_open(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-field-escape");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    enter_on("editor", &mut cx);
    cx.simulate_input("nano");
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(settings_are_open(&window, &mut cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

/// Whether a row's text field is open in the palette.
fn is_editing(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, cx| this.palette().unwrap().read(cx).is_editing())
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
    click("setting-label-check-for-updates", 1, &mut cx);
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
    click("setting-control-check-for-updates", 1, &mut cx);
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
fn an_edit_of_the_files_font_size_ends_the_problem_of_the_text_the_palette_refused(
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
    // The field is as wide as its text, so a click at its left end puts the cursor before it.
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
    // The palette opens on the font's row, so an empty query keeps it.
    for query in ["editor", ""] {
        enter_on(query, &mut cx);
        cx.simulate_keystrokes(&crate::test_keys("enter"));
        cx.simulate_keystrokes(&crate::test_keys("escape"));
    }
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[gpui::test]
fn the_last_row_of_the_settings_opens_the_config_file(cx: &mut TestAppContext) {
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
    assert!(!settings_are_open(&window, &mut cx));
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(folder.join("opened")).is_ok_and(|text| text == "config.toml\n")
    });
}

#[gpui::test]
fn a_click_on_a_row_acts_on_it_as_enter_does(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-click");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    click("setting-label-theme-mode", 1, &mut cx);
    assert_eq!(
        selected_row(&window, &mut cx),
        Row::Setting(Setting::ThemeMode)
    );
    wait_for("the appearance is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "theme-mode = \"light\"\n")
    });
}

/// A window 1400 by 900 pixels with the sidebar, high enough for every row at both font sizes
/// and wide enough for the palette's whole width, whose config file the app watches.
fn tall_window(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let (window, cx, path) = open_with_config(&testing::folder(name), "", cx);
    cx.simulate_resize(size(px(1400.), px(900.)));
    (window, cx, path)
}

/// Writes a config file at `path` that sets only the font size `font_size`, and waits until
/// the window shows it.
fn write_font_size(path: &Path, font_size: f32, cx: &mut VisualTestContext) {
    std::fs::write(path, format!("[font]\nsize = {font_size}\n")).unwrap();
    wait_for("the font size of the file", cx, |cx| {
        cx.update(|_, cx| look::font_size(cx))
            .total_cmp(&font_size)
            .is_eq()
    });
}

/// The settings that the platform shows as rows, before "Open the config file".
fn shown_settings() -> Vec<Setting> {
    SettingsScope::new(Platform::current())
        .rows()
        .iter()
        .filter_map(|row| match row {
            Row::Setting(setting) => Some(*setting),
            Row::OpenConfig => None,
        })
        .collect()
}

/// The bounds of the control of each setting that shows.
fn controls(cx: &mut VisualTestContext) -> Vec<Bounds<Pixels>> {
    shown_settings()
        .into_iter()
        .map(|setting| bounds(format!("setting-control-{}", setting.key()).leak(), cx))
        .collect()
}

#[gpui::test]
fn the_scope_shows_every_row_without_a_scroll(cx: &mut TestAppContext) {
    let (_, mut cx, path) = tall_window("settings-rows", cx);
    for font_size in SIZES {
        write_font_size(&path, font_size, &mut cx);
        press("cmd-,", &mut cx);
        let count = shown_settings().len() + 1;
        if cfg!(target_os = "macos") {
            assert_eq!(count, 12, "with Option as Meta on macOS");
        }
        let footer = bounds("palette-footer", &mut cx);
        for index in 0..count {
            let row = bounds(format!("palette-row-{index}").leak(), &mut cx);
            assert!(
                row.bottom() <= footer.top(),
                "row {index} shows above the footer at size {font_size}"
            );
        }
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn a_control_ends_12_from_the_boxs_edge(cx: &mut TestAppContext) {
    let (_, mut cx, path) = tall_window("settings-control-end", cx);
    for font_size in SIZES {
        write_font_size(&path, font_size, &mut cx);
        press("cmd-,", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        for (control, setting) in controls(&mut cx).into_iter().zip(shown_settings()) {
            assert_near(
                palette.right() - control.right(),
                12.,
                &format!("the control of {} at size {font_size}", setting.key()),
            );
        }
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_box_keeps_its_height_and_a_value_its_place_as_the_selection_moves_over_every_row(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, path) = tall_window("settings-height", cx);
    for font_size in SIZES {
        write_font_size(&path, font_size, &mut cx);
        press("cmd-,", &mut cx);
        let first = bounds("palette-box", &mut cx);
        let first_controls = controls(&mut cx);
        for step in 1..=shown_settings().len() {
            press("down", &mut cx);
            let at = format!("at size {font_size}, {step} rows down");
            assert_eq!(bounds("palette-box", &mut cx), first, "the box {at}");
            assert_eq!(controls(&mut cx), first_controls, "the controls {at}");
        }
        press("escape", &mut cx);
    }
}

/// Screen check 6 found the "0" of "Notify after seconds" at 916.5 between minus and plus, and at
/// 941 at the row's right end once Enter opened its field, at font size 12, and 1028 and 1062 at
/// 16.
#[gpui::test]
fn enter_on_a_text_or_a_number_opens_its_field_with_the_value_where_the_row_showed_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) = tall_window("settings-field-place", cx);
    let rows = [
        Setting::FontFamily,
        Setting::FontSize,
        Setting::Shell,
        Setting::Editor,
        Setting::NotifyAfterSeconds,
    ];
    for font_size in SIZES {
        std::fs::write(
            &path,
            format!("notify-after-seconds = 0\n\n[font]\nsize = {font_size}\n"),
        )
        .unwrap();
        wait_for("the font size of the file", &mut cx, |cx| {
            cx.update(|_, cx| look::font_size(cx))
                .total_cmp(&font_size)
                .is_eq()
        });
        press("cmd-,", &mut cx);
        for setting in rows {
            while selected_row(&window, &mut cx) != Row::Setting(setting) {
                press("down", &mut cx);
            }
            let key = setting.key();
            let value = bounds(format!("setting-value-{key}").leak(), &mut cx);
            press("enter", &mut cx);
            assert!(is_editing(&window, &mut cx), "{key}");
            let field = bounds("setting-field", &mut cx);
            // A number's field holds its text in its middle, and a text's field at its right end.
            let (shown, edited) =
                if matches!(setting, Setting::FontSize | Setting::NotifyAfterSeconds) {
                    (value.center().x, field.center().x)
                } else {
                    (value.right(), field.right())
                };
            // The layout rounds each edge to a device pixel, half a pixel on the test's screen.
            assert!(
                (f32::from(edited - shown)).abs() <= 0.5,
                "the value of {key} at size {font_size} moves from {value:?} to {field:?}"
            );
            press("escape", &mut cx);
        }
        press("escape", &mut cx);
    }
}

/// The field of a number lies between minus and plus, as wide as the text typed into it.
#[gpui::test]
fn a_numbers_field_widens_with_the_typed_text_between_minus_and_plus(cx: &mut TestAppContext) {
    let (_, mut cx, _) = tall_window("settings-field-widens", cx);
    press("cmd-, down enter", &mut cx);
    cx.simulate_input("86400");
    cx.run_until_parked();
    let field = bounds("setting-field", &mut cx);
    let typed = cx.update(|window, cx| look::text_width("86400", FontWeight::MEDIUM, window, cx));
    assert!(
        (f32::from(field.size.width) - typed).abs() <= 1.,
        "{field:?} holds {typed}"
    );
    let control = bounds("setting-control-font.size", &mut cx);
    let step = cx.update(|_, cx| look::parts::controls::row_control_height(cx));
    assert!(
        (f32::from(control.right() - field.right()) - step).abs() <= 1.,
        "{field:?} ends a step before {control:?}"
    );
}

/// The first press of a double click on plus while a number's field is open writes the field,
/// and the second lands on plus before the file shows the field's number. The bug review of
/// omni-fixes-8 found it stepping from 12, so it wrote 13 over the typed 20.
#[gpui::test]
fn a_double_click_on_plus_while_a_numbers_field_is_open_steps_from_the_typed_number(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, path) = tall_window("settings-field-plus-twice", cx);
    write_font_size(&path, 12., &mut cx);
    press("cmd-, down enter", &mut cx);
    cx.simulate_input("20");
    let control = bounds("setting-control-font.size", &mut cx);
    let step = cx.update(|_, cx| look::parts::controls::row_control_height(cx));
    let plus = gpui::point(control.right() - px(step / 2.), control.center().y);
    click_at(plus, 2, &mut cx);
    wait_for("a font size past the typed one", &mut cx, |_| {
        std::fs::read_to_string(&path)
            .is_ok_and(|text| text != "[font]\nsize = 12\n" && text != "[font]\nsize = 20\n")
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font]\nsize = 21\n"
    );
}

/// The bug review of omni-fixes-8 found a long number pushing the stepper over the row's label,
/// because the field grew with its text.
#[gpui::test]
fn a_long_number_in_its_field_stays_between_minus_and_plus_right_of_the_label(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, _) = tall_window("settings-field-long", cx);
    press("cmd-, down enter", &mut cx);
    cx.simulate_input(&"1".repeat(120));
    cx.run_until_parked();
    let label = bounds("setting-label-font.size", &mut cx);
    let control = bounds("setting-control-font.size", &mut cx);
    let field = bounds("setting-field", &mut cx);
    let step = cx.update(|_, cx| look::parts::controls::row_control_height(cx));
    assert!(
        control.left() >= label.right(),
        "the stepper {control:?} covers the label {label:?}"
    );
    assert!(
        field.left() >= control.left() + px(step) - px(0.5)
            && field.right() <= control.right() - px(step) + px(0.5),
        "the field {field:?} lies outside the stepper {control:?}"
    );
}

/// The bug review of omni-fixes-8 found an emptied number field 0 pixels wide, without a caret
/// and without room for a click.
#[gpui::test]
fn an_emptied_numbers_field_keeps_the_values_least_width_and_takes_a_click(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) = tall_window("settings-field-empty", cx);
    press("cmd-, down enter backspace", &mut cx);
    let field = bounds("setting-field", &mut cx);
    let step = cx.update(|_, cx| look::parts::controls::row_control_height(cx));
    assert!(
        (f32::from(field.size.width) - step).abs() <= 0.5,
        "the empty field is {field:?}"
    );
    let control = bounds("setting-control-font.size", &mut cx);
    assert!(
        (f32::from(field.center().x - control.center().x)).abs() <= 0.5,
        "the empty field {field:?} lies in the middle of {control:?}"
    );
    click_at(field.center(), 1, &mut cx);
    assert!(is_editing(&window, &mut cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

#[gpui::test]
fn a_click_on_a_segment_writes_that_choice(cx: &mut TestAppContext) {
    let (_, mut cx, path) = tall_window("settings-segment", cx);
    for font_size in SIZES {
        write_font_size(&path, font_size, &mut cx);
        press("cmd-,", &mut cx);
        click("setting-segment-theme-mode-dark", 1, &mut cx);
        let written = format!("theme-mode = \"dark\"\n[font]\nsize = {font_size}\n");
        wait_for("the appearance is written", &mut cx, |_| {
            std::fs::read_to_string(&path).is_ok_and(|text| text == written)
        });
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn a_click_on_plus_writes_the_next_number(cx: &mut TestAppContext) {
    let (window, mut cx, path) = tall_window("settings-plus", cx);
    for font_size in SIZES {
        write_font_size(&path, font_size, &mut cx);
        press("cmd-,", &mut cx);
        click("setting-plus-font.size", 1, &mut cx);
        let written = format!("[font]\nsize = {}\n", font_size + 1.);
        wait_for("the next font size is written", &mut cx, |_| {
            std::fs::read_to_string(&path).is_ok_and(|text| text == written)
        });
        assert_eq!(
            selected_row(&window, &mut cx),
            Row::Setting(Setting::FontSize)
        );
        assert!(!is_editing(&window, &mut cx));
        press("escape", &mut cx);
    }
}

/// A write that fails leaves the file at the number the stepper stepped from, so the next step
/// starts from that number again.
#[gpui::test]
fn after_a_failed_write_plus_steps_from_the_number_in_the_file(cx: &mut TestAppContext) {
    let folder = testing::folder("settings-plus-fails");
    let path = folder.join("config.toml");
    std::fs::write(&path, "[font\n").unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.simulate_resize(size(px(1400.), px(900.)));
    cx.update(|_, cx| settings::set_config_path(path.clone(), cx));
    press("cmd-,", &mut cx);
    click("setting-plus-font.size", 1, &mut cx);
    wait_for("the write fails", &mut cx, |cx| {
        cx.update(|_, cx| settings::write_problem(cx).is_some())
    });

    std::fs::write(&path, "[font]\n").unwrap();
    click("setting-plus-font.size", 1, &mut cx);
    wait_for("the next font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text != "[font]\n")
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font]\nsize = 13\n"
    );
    assert!(settings_are_open(&window, &mut cx));
}

/// The screenshot window has the light theme.
mod screenshots {
    use super::*;
    use crate::colors::Theme;

    /// The part of the focused terminal left of the palette, which runs from 160 to 740 in the
    /// grid's middle, clear of its shadows.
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

    /// Opens "Choose theme" in the place of the palette on Settings, on the list of the
    /// appearance that shows. "Theme for light" is the fourth row and "Theme for dark" the
    /// fifth.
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

    /// Prints a row of red blocks in the focused terminal, and checks that neither the palette
    /// on Settings nor "Choose theme" in its place changes them or the terminal's background
    /// beside it.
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
        assert_eq!(pixels(&settings), before, "beside the settings");

        choose_theme_in_place(&mut cx, window, dark);
        let picker = screenshot(&mut cx, window);
        dump(&picker, &format!("{name}-choose-theme"));
        assert_ne!(picker, settings, "choose theme is open");
        assert_eq!(pixels(&picker), before, "beside choose theme");
    }

    #[test]
    fn a_terminal_beside_the_settings_and_choose_theme_keeps_its_colors_in_light_mode() {
        the_terminal_beside_keeps_its_colors("shot-settings-light", &Theme::light(), false);
    }

    #[test]
    fn a_terminal_beside_the_settings_and_choose_theme_keeps_its_colors_in_dark_mode() {
        the_terminal_beside_keeps_its_colors("shot-settings-dark", &Theme::dark(), true);
    }

    #[test]
    fn a_number_rows_field_shows_its_selected_value_where_the_stepper_showed_it() {
        let (mut cx, window) = window_in("shot-settings-field", false);
        dispatch(&mut cx, window, crate::actions::Settings);
        dispatch(&mut cx, window, crate::actions::SelectNext);
        let stepper = screenshot(&mut cx, window);
        dispatch(&mut cx, window, crate::actions::Confirm);
        let field = screenshot(&mut cx, window);
        dump(&field, "settings-field");
        // "Font size" holds its default 12, dim, in the selected row, and its field holds it in
        // the text color. The palette runs from 160 to 740 in the grid's middle, and the
        // stepper ends 12 inside it, at 728: plus from 704, the value between 680 and 704, and
        // minus before it. The chips of other rows have the selected row's background too, so
        // the row's band comes from the strip left of its icon, where only the row's background
        // lies. The rows lie from 104 to 400, above the footer and the shadow under the box.
        let theme = Theme::light();
        let fill = look::selection(&theme, theme.box_background);
        let (_, ys) = extent_where(&field, 166.0..171.0, 104.0..400.0, near(fill.into()));
        let ys = ys.start as f32 / SCALE..ys.end as f32 / SCALE;
        let value = |image: &RgbaImage, color: Rgb| {
            let (xs, _) = extent_where(
                image,
                680.0..704.0,
                ys.clone(),
                near(look::hsla(color).into()),
            );
            xs.start as f32 / SCALE..xs.end as f32 / SCALE
        };
        let (shown, edited) = (value(&stepper, theme.dim), value(&field, theme.foreground));
        assert!(
            (edited.start - shown.start).abs() <= 1. && (edited.end - shown.end).abs() <= 1.,
            "the value moves from {shown:?} to {edited:?}"
        );
    }
}

#[gpui::test]
fn a_click_beside_the_palette_writes_the_open_field_and_closes_the_palette(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("settings-field-beside");
    let (window, mut cx, path) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-, down enter"));
    assert!(is_editing(&window, &mut cx));
    cx.simulate_input("14");
    // The Sidebar's switch lies beside the palette.
    click("sidebar-segment-changes", 1, &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    wait_for("the font size is written", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "[font]\nsize = 14\n")
    });
}
