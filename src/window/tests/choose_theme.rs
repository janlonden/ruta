//! "Choose theme" over the window: the window shows the selected theme, Enter writes it into the
//! config file, and Esc or the window going away goes back to the theme in use.

// A color reads as the six digits of `#rrggbb`, as in the theme files.
#![allow(clippy::unreadable_literal)]

use gpui::TestAppContext;

use super::system::{SIZES, assert_near, set_font_size};
use super::*;
use crate::colors::{Theme, rgb};
use crate::settings_scope::{Row, Setting};
use crate::themes::Appearance;

/// The terminal background of Catppuccin Latte, its theme for light.
const LATTE: Rgb = rgb(0xeff1f5);
/// The terminal background of Catppuccin Mocha, its theme for dark.
const MOCHA: Rgb = rgb(0x1e1e2e);

/// A window whose config file is `text` at `folder/ruta/config.toml`, which the app watches as
/// it watches the real one, so a write reloads it.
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

/// The terminal background of the colors that show.
fn terminal_background(cx: &mut VisualTestContext) -> Rgb {
    cx.update(|_, cx| look::theme(cx).terminal_background)
}

/// The appearance whose list "Choose theme" shows, or `None` while it is closed.
fn picker_appearance(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<Appearance> {
    window
        .read_with(cx, |this, cx| {
            this.theme_picker()
                .map(|view| view.read(cx).picker().appearance())
        })
        .unwrap()
}

fn choose_theme(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("choose theme", cx);
}

#[gpui::test]
fn the_window_shows_the_selected_theme_and_enter_writes_the_theme_of_each_appearance(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("choose-theme-enter");
    let (window, mut cx, path) = open_with_config(&folder, "# mine\neditor = \"vim\"\n", cx);
    choose_theme(&mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Light));
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );

    // Ruta is in use, and Catppuccin comes after it.
    press("down", &mut cx);
    assert_eq!(terminal_background(&mut cx), LATTE);
    // The other appearance's key shows the list for dark, and the window shows dark.
    press("tab", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Dark));
    assert_eq!(
        terminal_background(&mut cx),
        Theme::dark().terminal_background
    );
    press("down", &mut cx);
    assert_eq!(terminal_background(&mut cx), MOCHA);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# mine\neditor = \"vim\"\n"
    );

    // Enter keeps both and gives the window its own appearance back, light.
    press("enter", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), None);
    assert_eq!(terminal_background(&mut cx), LATTE);
    wait_for("both themes are written", &mut cx, |cx| {
        settings_theme_name(Appearance::Dark, cx) == "Catppuccin"
            && settings_theme_name(Appearance::Light, cx) == "Catppuccin"
    });
    assert_eq!(terminal_background(&mut cx), LATTE);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# mine\neditor = \"vim\"\n\n[theme]\nlight = \"Catppuccin\"\ndark = \"Catppuccin\"\n"
    );
}

#[gpui::test]
fn with_no_theme_matching_the_window_shows_the_theme_in_use_and_enter_does_nothing(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("choose-theme-no-match");
    let (window, mut cx, path) = open_with_config(&folder, "editor = \"vim\"\n", cx);
    choose_theme(&mut cx);
    // "Solarized" holds a z, and no theme holds "zz".
    cx.simulate_input("z");
    cx.run_until_parked();
    assert_ne!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );
    cx.simulate_input("z");
    cx.run_until_parked();
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );

    press("enter", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Light));
    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "editor = \"vim\"\n"
    );
}

/// The name of the theme in use for `appearance`, from the config file the app last read.
fn settings_theme_name(appearance: Appearance, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| settings::config(cx).theme_name(appearance).to_string())
}

#[gpui::test]
fn escape_goes_back_to_the_theme_in_use_and_leaves_the_file_as_it_was(cx: &mut TestAppContext) {
    let folder = testing::folder("choose-theme-escape");
    let text = "[theme]\nlight = \"Catppuccin\" # soft\n";
    let (window, mut cx, path) = open_with_config(&folder, text, cx);
    assert_eq!(terminal_background(&mut cx), LATTE);
    choose_theme(&mut cx);
    press("down", &mut cx);
    assert_ne!(terminal_background(&mut cx), LATTE);

    press("escape", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), None);
    assert_eq!(terminal_background(&mut cx), LATTE);
    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[gpui::test]
fn a_click_beside_choose_theme_goes_back_to_the_theme_in_use(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("choose-theme-click"), cx);
    choose_theme(&mut cx);
    press("down", &mut cx);
    assert_eq!(terminal_background(&mut cx), LATTE);
    let grid = bounds("grid", &mut cx);
    click_at(
        gpui::point(grid.left() + px(10.), grid.bottom() - px(10.)),
        1,
        &mut cx,
    );
    assert_eq!(picker_appearance(&window, &mut cx), None);
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );
}

#[gpui::test]
fn the_pointer_over_a_row_leaves_the_selection_and_a_click_keeps_the_row(cx: &mut TestAppContext) {
    let folder = testing::folder("choose-theme-pointer");
    let (window, mut cx, _) = open_with_config(&folder, "", cx);
    choose_theme(&mut cx);
    let row = bounds("palette-row-1", &mut cx).center();
    cx.simulate_mouse_move(row, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let selected = window
        .read_with(&cx, |this, cx| {
            this.theme_picker()
                .unwrap()
                .read(cx)
                .picker()
                .selected_index()
        })
        .unwrap();
    assert_eq!(selected, 0);
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );

    click_at(row, 1, &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), None);
    wait_for("the theme is written", &mut cx, |cx| {
        settings_theme_name(Appearance::Light, cx) == "Catppuccin"
    });
}

/// A window 1100 by 700 pixels with the sidebar, as the palette's window tests have it.
fn wide_window(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx) = open(&testing::folder(name), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    (window, cx)
}

#[gpui::test]
fn a_theme_row_of_the_settings_opens_themes_on_its_appearance_in_the_palettes_box(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = wide_window("choose-theme-settings-row", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-,", &mut cx);
        let settings = bounds("palette-box", &mut cx);
        let scope_row = bounds("palette-scope-All", &mut cx);
        type_line("theme for dark", &mut cx);
        assert_eq!(
            picker_appearance(&window, &mut cx),
            Some(Appearance::Dark),
            "{at}"
        );
        assert_eq!(
            terminal_background(&mut cx),
            Theme::dark().terminal_background,
            "{at}"
        );
        let themes = bounds("palette-box", &mut cx);
        assert_eq!(
            (themes.origin, themes.size.width),
            (settings.origin, settings.size.width),
            "the box keeps its place {at}"
        );
        // The row of scopes gives way to the arrow back to Settings and the switch of
        // "Light" and "Dark", which ends where the rows end.
        assert!(cx.debug_bounds("palette-scope-All").is_none(), "{at}");
        let back = bounds("themes-back", &mut cx);
        let switch = bounds("themes-appearances", &mut cx);
        assert_eq!(back.top(), scope_row.top(), "the arrow's top {at}");
        assert_eq!(switch.top(), scope_row.top(), "the switch's top {at}");
        assert_eq!(back.left(), bounds("palette-row-0", &mut cx).left(), "{at}");
        assert_eq!(
            switch.right(),
            bounds("palette-row-0", &mut cx).right(),
            "{at}"
        );

        press("escape", &mut cx);
        assert_eq!(picker_appearance(&window, &mut cx), None, "{at}");
        assert_eq!(
            selected_setting(&window, &mut cx),
            Some(Row::Setting(Setting::ThemeDark)),
            "{at}"
        );
        assert_eq!(
            terminal_background(&mut cx),
            Theme::light().terminal_background,
            "{at}"
        );
        press("escape", &mut cx);
        assert_eq!(selected_setting(&window, &mut cx), None, "{at}");
    }
}

#[gpui::test]
fn a_click_on_light_shows_its_list_in_the_palettes_box(cx: &mut TestAppContext) {
    let (window, mut cx) = wide_window("choose-theme-click-light", cx);
    press("cmd-,", &mut cx);
    type_line("theme for dark", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Dark));
    let switch = bounds("themes-appearances", &mut cx);
    assert!(switch.contains(&bounds("theme-appearance-light", &mut cx).center()));
    click("theme-appearance-light", 1, &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Light));
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );
    // The query field keeps the keyboard, so typing still filters the list.
    cx.simulate_input("cat");
    cx.run_until_parked();
    assert_eq!(terminal_background(&mut cx), LATTE);
    click("theme-appearance-dark", 1, &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), Some(Appearance::Dark));
}

#[gpui::test]
fn choose_theme_shows_in_the_palettes_box_and_the_windows_show_the_theme_as_the_selection_moves(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = wide_window("choose-theme-palette-box", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        press("cmd-shift-p", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        press("escape", &mut cx);
        choose_theme(&mut cx);
        assert_eq!(
            picker_appearance(&window, &mut cx),
            Some(Appearance::Light),
            "{at}"
        );
        let themes = bounds("palette-box", &mut cx);
        assert_eq!(
            (themes.origin, themes.size.width),
            (palette.origin, palette.size.width),
            "the box takes the palette's place {at}"
        );
        assert!(cx.debug_bounds("themes-back").is_none(), "{at}");
        // A row's swatch lies where a row's icon lies, under the field's icon.
        let swatch = bounds("theme-swatch-0", &mut cx);
        assert_eq!(
            swatch.left(),
            bounds("palette-query-icon", &mut cx).left(),
            "the swatch {at}"
        );
        assert_eq!(swatch.size.width, swatch.size.height, "the swatch {at}");
        // "in use" ends where a row's key ends, 12 from the box's edge.
        assert_eq!(
            themes.right() - bounds("theme-note-0", &mut cx).right(),
            px(12.),
            "the note {at}"
        );

        press("down", &mut cx);
        assert_eq!(terminal_background(&mut cx), LATTE, "{at}");
        press("down", &mut cx);
        assert_ne!(terminal_background(&mut cx), LATTE, "{at}");
        press("up", &mut cx);
        assert_eq!(terminal_background(&mut cx), LATTE, "{at}");
        press("escape", &mut cx);
        assert_eq!(picker_appearance(&window, &mut cx), None, "{at}");
    }
}

#[gpui::test]
fn enter_in_the_list_from_the_settings_keeps_the_theme_and_goes_back_to_the_palette(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("choose-theme-sheet-enter");
    let (window, mut cx, _) = open_with_config(&folder, "", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    type_line("theme for light", &mut cx);
    press("down", &mut cx);
    press("enter", &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), None);
    assert_eq!(
        selected_setting(&window, &mut cx),
        Some(Row::Setting(Setting::ThemeLight))
    );
    assert_eq!(terminal_background(&mut cx), LATTE);
    wait_for("the theme is written", &mut cx, |cx| {
        settings_theme_name(Appearance::Light, cx) == "Catppuccin"
    });
}

#[gpui::test]
fn the_arrow_back_gives_the_palette_back_on_settings(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("choose-theme-sheet-back"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    type_line("theme for light", &mut cx);
    press("down", &mut cx);
    click("themes-back", 1, &mut cx);
    assert_eq!(picker_appearance(&window, &mut cx), None);
    assert_eq!(
        selected_setting(&window, &mut cx),
        Some(Row::Setting(Setting::ThemeLight))
    );
    assert_eq!(
        terminal_background(&mut cx),
        Theme::light().terminal_background
    );
}

#[gpui::test]
fn choose_theme_from_the_palette_has_no_arrow_back(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("choose-theme-no-back"), cx);
    choose_theme(&mut cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("themes-back").is_none());
}

/// Opens two windows and selects Catppuccin in "Choose theme" of the second, so both show
/// Latte on trial. Returns the first window's context, and the second window with its own.
fn two_windows_with_a_theme_on_trial(
    name: &str,
    cx: &mut TestAppContext,
) -> (
    VisualTestContext,
    WindowHandle<RutaWindow>,
    VisualTestContext,
) {
    let (_, mut first) = open(&testing::folder(&format!("{name}-first")), cx);
    let (second, mut second_cx) = open(&testing::folder(&format!("{name}-second")), cx);
    choose_theme(&mut second_cx);
    press("down", &mut second_cx);
    assert_eq!(terminal_background(&mut first), LATTE);
    (first, second, second_cx)
}

#[gpui::test]
fn the_last_shell_of_the_window_with_choose_theme_ending_ends_the_theme_on_trial(
    cx: &mut TestAppContext,
) {
    let (mut first, second, mut second_cx) =
        two_windows_with_a_theme_on_trial("choose-theme-last-shell", cx);
    let id = focused(&second, &mut second_cx);
    exit_shell(&second, id, &mut second_cx);
    wait_for("the second window goes away", &mut first, |cx| {
        second.read_with(cx, |_, _| ()).is_err()
    });
    assert_eq!(
        terminal_background(&mut first),
        Theme::light().terminal_background
    );
}

#[gpui::test]
fn closing_the_window_with_choose_theme_ends_the_theme_on_trial(cx: &mut TestAppContext) {
    let (mut first, _, mut second_cx) = two_windows_with_a_theme_on_trial("choose-theme-close", cx);
    assert!(second_cx.simulate_close());
    second_cx.update(|window, _| window.remove_window());
    first.run_until_parked();
    assert_eq!(
        terminal_background(&mut first),
        Theme::light().terminal_background
    );
}

#[gpui::test]
fn esc_in_choose_theme_of_one_window_leaves_the_theme_that_another_window_selected(
    cx: &mut TestAppContext,
) {
    let (mut first, _, mut second_cx) =
        two_windows_with_a_theme_on_trial("choose-theme-two-pickers", cx);
    choose_theme(&mut first);
    press("down", &mut first);
    press("down", &mut first);
    let selected = terminal_background(&mut first);
    assert_ne!(selected, LATTE);
    press("escape", &mut second_cx);
    first.run_until_parked();
    assert_eq!(terminal_background(&mut first), selected);
}

/// Opens two windows with the system in light mode and shows the list for dark in "Choose
/// theme" of the first, so both show dark. Then opens "Choose theme" in the second, which opens
/// on the list for dark too. Returns the first window's context and the second's. No test
/// watches a config file here, so Enter writes nothing and nothing reloads.
fn two_windows_while_the_list_for_dark_shows(
    name: &str,
    cx: &mut TestAppContext,
) -> (VisualTestContext, VisualTestContext) {
    let (_, mut first) = open(&testing::folder(&format!("{name}-first")), cx);
    let (second, mut second_cx) = open(&testing::folder(&format!("{name}-second")), cx);
    choose_theme(&mut first);
    press("tab", &mut first);
    assert_eq!(first.update(|_, cx| look::appearance(cx)), Appearance::Dark);
    choose_theme(&mut second_cx);
    assert_eq!(
        picker_appearance(&second, &mut second_cx),
        Some(Appearance::Dark)
    );
    (first, second_cx)
}

#[gpui::test]
fn enter_keeps_a_theme_for_light_while_another_window_shows_the_list_for_dark(
    cx: &mut TestAppContext,
) {
    let (_, mut second) = two_windows_while_the_list_for_dark_shows("choose-theme-keep-light", cx);
    press("tab", &mut second);
    press("down", &mut second);
    press("enter", &mut second);
    assert_eq!(
        second.update(|_, cx| look::appearance(cx)),
        Appearance::Light
    );
    assert_eq!(terminal_background(&mut second), LATTE);
}

#[gpui::test]
fn enter_keeps_a_theme_for_dark_while_another_window_shows_the_list_for_dark(
    cx: &mut TestAppContext,
) {
    let (_, mut second) = two_windows_while_the_list_for_dark_shows("choose-theme-keep-dark", cx);
    press("down", &mut second);
    assert_eq!(terminal_background(&mut second), MOCHA);
    press("enter", &mut second);
    assert_eq!(
        second.update(|_, cx| look::appearance(cx)),
        Appearance::Light
    );
    assert_eq!(
        terminal_background(&mut second),
        Theme::light().terminal_background
    );
}

/// The screenshot window has the light theme.
mod screenshots {
    use super::*;

    #[test]
    fn the_whole_window_is_painted_in_the_selected_theme() {
        let (mut cx, window) = open_headless(
            &testing::folder("shot-choose-theme"),
            size(px(900.), px(480.)),
            RutaWindow::without_sidebar,
        );
        dispatch(&mut cx, window, crate::actions::ChooseTheme);
        dispatch(&mut cx, window, crate::actions::SelectNext);
        let image = screenshot(&mut cx, window);
        dump(&image, "choose-theme");
        // The toolbar right of the box has Catppuccin Latte's window background, and the
        // terminal under the bottom of the grid its focused terminal background.
        assert!(area_is(&image, 800.0..880.0, 2.0..8.0, rgb(0xdce0e8)));
        assert!(area_has(&image, 100.0..800.0, 440.0..470.0, is(LATTE)));
        assert!(!area_has(
            &image,
            0.0..900.0,
            0.0..480.0,
            is(Theme::light().terminal_background)
        ));
    }
}

#[gpui::test]
fn a_themes_name_and_its_note_draw_in_the_one_font(cx: &mut TestAppContext) {
    let (_window, mut cx) = wide_window("choose-theme-one-font", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        choose_theme(&mut cx);
        // The test text system gives each character of a font the same width, so the font
        // size tells the one font from a label's.
        let character = cx.update(|window, cx| f32::from(look::character_width(window, cx)));
        let note = bounds("theme-note-0", &mut cx);
        // A text element's box rounds the text's width up to a whole pixel.
        assert_near(
            note.size.width,
            (character * 6.).ceil(),
            &format!("in use {at}"),
        );
        assert_eq!(
            bounds("theme-name-0", &mut cx).size.height,
            note.size.height,
            "the name's line {at}"
        );
        press("escape", &mut cx);
    }
}
