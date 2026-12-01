//! The text that a key press types into the sidebar, whose letters jump to an entry. This
//! module is in the shell, because it reads GPUI's key event.

use gpui::KeyDownEvent;

/// The text that a key types, or `None` for a key that types nothing, such as a chord with Cmd
/// or Ctrl.
pub(crate) fn typed(event: &KeyDownEvent) -> Option<&str> {
    let keystroke = &event.keystroke;
    let modifiers = keystroke.modifiers;
    if modifiers.control || modifiers.platform || modifiers.function {
        return None;
    }
    keystroke
        .key_char
        .as_deref()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
}
