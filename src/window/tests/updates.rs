//! The update pill, the palette's entries of an Update, the About dialog's line and the
//! terminal "Update Ruta". The tests set the Update as a check would and the changed program
//! file as the watch would, make no request, and replace the install command
//! (`docs/design.md`, Updates).

use super::*;
use crate::actions::{About, RenameTerminal};
use crate::update::Update;
use crate::updates;
use crate::window::updates::InstallCommand;

/// Opens a window in a folder named `name`, with the app's checks started and
/// `Update::example()` set as if a check had found it.
fn open_with_update(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx) = open(&testing::folder(name), cx);
    cx.update(|_, cx| {
        updates::start(cx);
        updates::set_update(Some(Update::example()), cx);
    });
    cx.run_until_parked();
    (window, cx)
}

/// Records that an install replaced the program file, as the watch would.
fn change_program_file(cx: &mut VisualTestContext) {
    cx.update(|_, cx| updates::set_program_changed(testing::folder("program").join("ruta"), cx));
}

/// Whether the toolbar has the update pill with `label`.
fn pill_reads(label: &str, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    let selector = format!("update-pill: {label}").leak();
    cx.debug_bounds(selector).is_some()
}

fn pill_is_drawn(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("update-pill").is_some()
}

#[gpui::test]
fn the_toolbar_shows_the_update_pill_only_while_there_is_an_update(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("update-pill"), cx);
    assert!(!pill_is_drawn(&mut cx));
    cx.update(|_, cx| updates::set_update(Some(Update::example()), cx));
    assert!(pill_is_drawn(&mut cx));
    cx.update(|_, cx| updates::set_update(None, cx));
    assert!(!pill_is_drawn(&mut cx));
}

#[gpui::test]
fn a_reload_that_turns_the_checks_off_hides_the_update_pill(cx: &mut TestAppContext) {
    let (_window, mut cx) = open_with_update("update-pill-off", cx);
    change_config("font.size = 14\n", &mut cx);
    assert!(pill_is_drawn(&mut cx));
    change_config("check-for-updates = false\n", &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    change_config("check-for-updates = true\n", &mut cx);
    assert!(!pill_is_drawn(&mut cx));
}

#[gpui::test]
fn the_palette_lists_the_install_and_the_release_notes_of_an_update(cx: &mut TestAppContext) {
    let (window, mut cx) = open_with_update("update-palette", cx);
    press("cmd-shift-p", &mut cx);
    let labels = palette_labels(&window, &mut cx);
    assert!(labels.contains(&"Install Ruta 0.4.0".to_string()));
    assert!(labels.contains(&"Open release notes for 0.4.0".to_string()));
}

#[gpui::test]
fn open_release_notes_opens_the_releases_page(cx: &mut TestAppContext) {
    let (window, mut cx) = open_with_update("update-release-notes", cx);
    press("cmd-shift-p", &mut cx);
    type_line("release notes", &mut cx);
    cx.run_until_parked();
    assert!(!palette_is_open(&window, &mut cx));
    assert_eq!(cx.opened_url(), Some(Update::example().url));
}

/// Replaces the install command with one that writes `installed` into `folder`, so a test
/// installs nothing.
fn install_into(folder: &Path, cx: &mut VisualTestContext) {
    let command = format!("echo installed > '{}/installed'", folder.display());
    cx.update(|_, cx| cx.set_global(InstallCommand(command)));
}

/// Whether the replaced install command has run in `folder`.
fn installed(folder: &Path) -> bool {
    std::fs::read_to_string(folder.join("installed")).is_ok_and(|text| text == "installed\n")
}

#[gpui::test]
fn a_click_on_the_update_pill_opens_the_terminal_update_ruta_and_types_the_install_command(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("update-install");
    let (window, mut cx) = open_with_update("update-install-window", cx);
    install_into(&folder, &mut cx);
    let first = focused(&window, &mut cx);

    let terminal = install(&window, &folder, &mut cx);
    assert_ne!(terminal, first);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert_eq!(title(&window, terminal, &mut cx), "Update Ruta");
    // The shell typed the command, so it shows, and the terminal stays open after it ends. The
    // shell host sends the echo to the window apart from the command's own write to the file,
    // so the screen can show it after the file exists. The test looks for the command's end:
    // the shell started at the first size of the terminal, and when the command arrives after
    // the shell's line editor started, the editor wraps the line at that width and writes its
    // end over its start.
    let end = format!(
        "{}/installed'",
        folder.file_name().unwrap().to_str().unwrap()
    );
    wait_for("the typed command shows", &mut cx, |cx| {
        screen_text(&window, terminal, cx).contains(&end)
    });
}

/// Clicks the update pill and waits until the terminal "Update Ruta" has run the install
/// command, which it returns.
fn install(
    window: &WindowHandle<RutaWindow>,
    folder: &Path,
    cx: &mut VisualTestContext,
) -> TerminalId {
    click("update-pill", 1, cx);
    wait_for("the install command runs", cx, |_| installed(folder));
    focused(window, cx)
}

#[gpui::test]
fn while_the_terminal_update_ruta_exists_the_pill_and_the_palette_focus_it(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("update-install-again");
    let (window, mut cx) = open_with_update("update-install-again-window", cx);
    install_into(&folder, &mut cx);
    let first = focused(&window, &mut cx);
    let terminal = install(&window, &folder, &mut cx);

    click_at(title_bounds(first, &mut cx).center(), 1, &mut cx);
    assert_eq!(focused(&window, &mut cx), first);
    click("update-pill", 1, &mut cx);
    assert_eq!(focused(&window, &mut cx), terminal);
    assert_eq!(rects(&window, &mut cx).len(), 2);

    click_at(title_bounds(first, &mut cx).center(), 1, &mut cx);
    press("cmd-shift-p", &mut cx);
    type_line("Install Ruta", &mut cx);
    cx.run_until_parked();
    assert_eq!(focused(&window, &mut cx), terminal);
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_click_after_the_terminal_update_ruta_closed_opens_a_new_one(cx: &mut TestAppContext) {
    let folder = testing::folder("update-install-closed");
    let (window, mut cx) = open_with_update("update-install-closed-window", cx);
    install_into(&folder, &mut cx);
    let terminal = install(&window, &folder, &mut cx);
    exit_shell(&window, terminal, &mut cx);
    wait_for("the terminal Update Ruta closes", &mut cx, |cx| {
        rects(&window, cx).len() == 1
    });
    std::fs::remove_file(folder.join("installed")).unwrap();

    let again = install(&window, &folder, &mut cx);
    assert_ne!(again, terminal);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert_eq!(title(&window, again, &mut cx), "Update Ruta");
}

#[gpui::test]
fn a_terminal_the_user_renamed_update_ruta_is_not_the_install_terminal(cx: &mut TestAppContext) {
    let folder = testing::folder("update-install-renamed");
    let (window, mut cx) = open_with_update("update-install-renamed-window", cx);
    install_into(&folder, &mut cx);
    let renamed = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    testing::type_line_at_once("Update Ruta", &mut cx);
    assert_eq!(title(&window, renamed, &mut cx), "Update Ruta");

    click("update-pill", 1, &mut cx);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert_ne!(focused(&window, &mut cx), renamed);
    wait_for("the install command runs", &mut cx, |_| installed(&folder));
}

#[gpui::test]
fn a_click_restores_the_terminal_update_ruta_from_the_minimized_bar(cx: &mut TestAppContext) {
    let folder = testing::folder("update-install-minimized");
    let (window, mut cx) = open_with_update("update-install-minimized-window", cx);
    install_into(&folder, &mut cx);
    let terminal = install(&window, &folder, &mut cx);
    press("cmd-m", &mut cx);
    assert_eq!(minimized(&window, &mut cx).len(), 1);

    click("update-pill", 1, &mut cx);
    assert_eq!(minimized(&window, &mut cx).len(), 0);
    assert_eq!(focused(&window, &mut cx), terminal);
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn the_about_dialog_says_that_the_update_is_available(cx: &mut TestAppContext) {
    let (_window, mut cx) = open_with_update("update-about", cx);
    cx.dispatch_action(About);
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(
        detail.ends_with("\n\nRuta 0.4.0 is available."),
        "the About dialog says {detail:?}"
    );
}

#[gpui::test]
fn about_ruta_in_the_palette_says_that_the_update_is_available(cx: &mut TestAppContext) {
    let (_window, mut cx) = open_with_update("update-palette-about", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("about", &mut cx);
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(
        detail.ends_with("\n\nRuta 0.4.0 is available."),
        "the About dialog says {detail:?}"
    );
}

#[gpui::test]
fn a_changed_program_file_turns_the_update_pill_into_restart_ruta(cx: &mut TestAppContext) {
    let (_window, mut cx) = open_with_update("update-restart-pill", cx);
    assert!(pill_reads("Update 0.4.0", &mut cx));
    change_program_file(&mut cx);
    assert!(pill_reads("Restart Ruta", &mut cx));
    assert!(!pill_reads("Update 0.4.0", &mut cx));
}

#[gpui::test]
fn a_changed_program_file_shows_restart_ruta_without_an_update(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("update-restart-alone"), cx);
    change_program_file(&mut cx);
    assert!(pill_reads("Restart Ruta", &mut cx));
}

#[gpui::test]
fn the_palette_lists_restart_ruta_in_place_of_the_install_once_the_program_file_changed(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_with_update("update-restart-palette", cx);
    change_program_file(&mut cx);
    press("cmd-shift-p", &mut cx);
    let labels = palette_labels(&window, &mut cx);
    assert!(labels.contains(&"Restart Ruta".to_string()));
    assert!(!labels.contains(&"Install Ruta 0.4.0".to_string()));
    assert!(labels.contains(&"Open release notes for 0.4.0".to_string()));
}

#[gpui::test]
fn a_reload_that_turns_the_checks_off_hides_restart_ruta_until_they_are_on_again(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_with_update("update-restart-off", cx);
    change_program_file(&mut cx);
    change_config("check-for-updates = false\n", &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    press("cmd-shift-p", &mut cx);
    let labels = palette_labels(&window, &mut cx);
    assert!(!labels.contains(&"Restart Ruta".to_string()));
    assert!(!labels.contains(&"Open release notes for 0.4.0".to_string()));
    press("escape", &mut cx);

    change_config("check-for-updates = true\n", &mut cx);
    assert!(pill_reads("Restart Ruta", &mut cx));
}

/// The update pill's tooltip in a screenshot window too narrow for the pill's label.
mod screenshots {
    use std::time::Duration;

    use gpui::{Modifiers, MouseMoveEvent, PlatformInput, point};

    use super::*;
    use crate::colors::Theme;

    /// The window's width: 126 logical pixels right of the toolbar's inset, too few for the
    /// pill's label beside the middle's padding. The inset differs by platform, because macOS
    /// keeps room for its window buttons, so a Linux window as wide as the Mac's had room for
    /// the label and showed no tooltip.
    const WIDTH: f32 = if cfg!(target_os = "macos") {
        look::TOOLBAR_INSET_MACOS
    } else {
        look::TOOLBAR_INSET
    } + 126.;

    /// A window of `WIDTH` by 240 logical pixels in dark mode with an update, whose pill shows
    /// only its icon, with the pointer resting on the icon until the tooltip shows. It gives
    /// the screenshot and the rows of the pill.
    fn tooltip_shot() -> (RgbaImage, Range<u32>) {
        let folder = testing::folder("shot-update-tooltip");
        let (mut cx, window) = open_headless_with(
            size(px(WIDTH), px(240.)),
            |cx| {
                updates::start(cx);
                updates::set_update(Some(Update::example()), cx);
            },
            |window, cx| RutaWindow::new(sh(), &folder, window, cx).without_sidebar(cx),
        );
        follow_appearance(&mut cx, window, appearance(true));
        repaint(&mut cx, window);
        let theme = Theme::dark();
        // The update button is tinted with the accent over the toolbar.
        let tint = crate::colors::mix(theme.accent, theme.window_background, 0.14);
        let button = near(look::hsla(tint).to_rgb());
        let (xs, ys) = extent_where(&screenshot(&mut cx, window), 0.0..WIDTH, 0.0..44.0, button);
        let at = point(
            px((xs.start + xs.end) as f32 / 2. / SCALE),
            px((ys.start + ys.end) as f32 / 2. / SCALE),
        );
        send(
            &mut cx,
            window,
            PlatformInput::MouseMove(MouseMoveEvent {
                position: at,
                pressed_button: None,
                modifiers: Modifiers::default(),
            }),
        );
        cx.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        repaint(&mut cx, window);
        (screenshot(&mut cx, window), ys)
    }

    #[test]
    fn the_tooltip_has_a_boxs_color_no_line_and_a_buttons_height() {
        let (image, button) = tooltip_shot();
        let theme = Theme::dark();
        let under = 0.0..WIDTH;
        // The rows of device pixels that the tooltip's box fills, more than 20 logical pixels
        // of each. The edges of letters and corners blend into the box color here and there.
        let rows: Vec<u32> = (0..image.height())
            .filter(|&y| {
                count(
                    &image,
                    under.clone(),
                    row(y as f32 / SCALE),
                    is(theme.box_background),
                ) > (20. * SCALE) as usize
            })
            .collect();
        let (Some(top), Some(bottom)) = (rows.first(), rows.last()) else {
            panic!("no box under the button");
        };
        let height = (bottom + 1 - top) as f32 / SCALE;
        let button = (button.end - button.start) as f32 / SCALE;
        assert!(
            (height - button).abs() <= 0.5,
            "{height} high, the button {button}"
        );
        // Kit's own tooltip is white with a light gray line in dark mode too. The box and a
        // pixel around it hold neither.
        let ys = *top as f32 / SCALE - 1.0..(bottom + 1) as f32 / SCALE + 1.;
        let (xs, _) = extent_where(&image, under, ys.clone(), is(theme.box_background));
        let xs = xs.start as f32 / SCALE - 1.0..xs.end as f32 / SCALE + 1.;
        let white = Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        let line = Rgb {
            r: 229,
            g: 229,
            b: 229,
        };
        for color in [white, line] {
            let near_color = near(look::hsla(color).into());
            assert!(
                !area_has(&image, xs.clone(), ys.clone(), near_color),
                "{color:?}"
            );
        }
    }
}
