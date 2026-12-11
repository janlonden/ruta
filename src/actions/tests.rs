//! Tests of the key bindings and the labels that they show.

use gpui::{KeyContext, Keystroke, TestAppContext};

use super::*;

#[test]
fn a_binding_has_the_label_that_the_palette_shows() {
    let restore = KeyBinding::new("ctrl-shift-1", RestoreMinimized(0), None);
    assert_eq!(binding_label(&restore, Platform::Linux), "Ctrl+Shift+1");
    let restore = KeyBinding::new("cmd-1", RestoreMinimized(0), None);
    assert_eq!(binding_label(&restore, Platform::MacOs), "⌘1");
    let copy_path = KeyBinding::new("ctrl-shift-alt-c", CopyPath, None);
    assert_eq!(
        binding_label(&copy_path, Platform::Linux),
        "Ctrl+Shift+Alt+C"
    );
    let close = KeyBinding::new("escape", ClosePreview, None);
    assert_eq!(binding_label(&close, Platform::Linux), "Escape");
    let swap = KeyBinding::new("ctrl-shift-super-left", CopyPath, None);
    assert_eq!(
        binding_label(&swap, Platform::Windows),
        "Ctrl+Shift+Win+Left"
    );
}

#[gpui::test]
fn the_swap_keys_reach_the_window_while_a_field_has_the_keyboard(cx: &mut TestAppContext) {
    assert_the_swap_keys_reach_the_window(
        &[WINDOW_CONTEXT, PALETTE_CONTEXT, crate::kit::FIELD_CONTEXT],
        cx,
    );
}

#[gpui::test]
fn the_swap_keys_reach_the_window_from_the_previews_editor(cx: &mut TestAppContext) {
    assert_the_swap_keys_reach_the_window(
        &[
            WINDOW_CONTEXT,
            SIDEBAR_CONTEXT,
            PREVIEW_CONTEXT,
            "Input mode=editor",
        ],
        cx,
    );
}

/// Checks that each default swap key runs swap in the keymap with `contexts`, the outermost
/// first, as `docs/design.md`, section "Keyboard", has it.
fn assert_the_swap_keys_reach_the_window(contexts: &[&str], cx: &mut TestAppContext) {
    cx.update(|cx| bind_keys(&Config::defaults(Platform::current()), cx));
    let contexts: Vec<_> = contexts
        .iter()
        .map(|context| KeyContext::parse(context).expect("the contexts are valid"))
        .collect();
    for direction in [
        Direction::Left,
        Direction::Down,
        Direction::Up,
        Direction::Right,
    ] {
        let keys = Command::Swap(direction).default_keys(Platform::current());
        let keystroke = Keystroke::parse(keys).expect("the default keys parse");
        let (bindings, _) = cx.update(|cx| {
            cx.key_bindings()
                .borrow()
                .bindings_for_input(&[keystroke], &contexts)
        });
        let winner = bindings.first().expect("a binding matches");
        assert!(
            winner.action().partial_eq(&Swap(direction)),
            "{keys} runs {}",
            winner.action().name()
        );
    }
}
