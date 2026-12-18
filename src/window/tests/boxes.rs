//! A box over the window keeps the keyboard until it closes, from `docs/design.md`, section
//! "Command palette".

use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn the_palette_keeps_the_keyboard_when_the_shell_of_another_terminal_exits(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("box-exit"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t cmd-shift-p"));
    assert!(palette_has_keyboard(&window, &mut cx));

    exit_shell(&window, first, &mut cx);
    wait_for("the other terminal closes", &mut cx, |cx| {
        rects(&window, cx).len() == 1
    });
    assert!(palette_is_open(&window, &mut cx));
    assert!(palette_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn a_window_key_in_the_palette_leaves_no_box_drawn_without_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("box-window-key"), cx);
    for key in ["cmd-t", "cmd-t", "cmd-alt-left", "cmd-m", "cmd-w"] {
        cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
        assert!(palette_has_keyboard(&window, &mut cx), "{key}");
        cx.simulate_keystrokes(&crate::test_keys(key));
        cx.run_until_parked();
        assert!(!palette_is_open(&window, &mut cx), "{key}");
        let id = focused(&window, &mut cx);
        assert!(has_keyboard(&window, id, &mut cx), "{key}");
    }
}

#[gpui::test]
fn the_terminal_of_the_config_file_closes_a_palette_that_opened_while_it_started(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("box-open-config");
    let (window, mut cx) = open_without_sidebar(&scratch, cx);
    let path = scratch.join("ruta").join("config.toml");
    cx.update(|_, cx| settings::set_config_path(path, cx));
    // The terminal opens once its folder is made, and the palette opens before that.
    cx.update(|window, cx| {
        window.dispatch_action(Box::new(crate::actions::OpenConfig), cx);
        window.dispatch_action(Box::new(CommandPalette), cx);
    });
    wait_for("the terminal of the config file opens", &mut cx, |cx| {
        rects(&window, cx).len() == 2
    });
    assert!(!palette_is_open(&window, &mut cx));
    let id = focused(&window, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
}
