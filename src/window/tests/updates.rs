//! The update pill, the palette's entries of an Update and the About dialog's line. The tests
//! set the Update as a check would and the changed program file as the watch would, and make
//! no request (`docs/design.md`, Updates).

use super::*;
use crate::actions::About;
use crate::update::Update;
use crate::updates;

/// The Update that the tests find.
fn update() -> Update {
    Update {
        version: "0.4.0".into(),
        url: "https://github.com/janlonden/ruta/releases/tag/v0.4.0".into(),
    }
}

/// Opens a window in a folder named `name`, with the app's checks started and `update()` set
/// as if a check had found it.
fn open_with_update(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx) = open(&testing::folder(name), cx);
    cx.update(|_, cx| {
        updates::start(cx);
        updates::set_update(Some(update()), cx);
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

/// The labels of the palette's entries.
fn palette_labels(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .matches()
                .iter()
                .map(|entry| entry.label.clone())
                .collect()
        })
        .unwrap()
}

#[gpui::test]
fn the_toolbar_shows_the_update_pill_only_while_there_is_an_update(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("update-pill"), cx);
    assert!(!pill_is_drawn(&mut cx));
    cx.update(|_, cx| updates::set_update(Some(update()), cx));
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
    assert_eq!(cx.opened_url(), Some(update().url));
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
