//! Tests of the labels that the key bindings show.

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
