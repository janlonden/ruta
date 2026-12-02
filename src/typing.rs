//! What a key event of GPUI types or presses: the text that the sidebar's letter jump reads,
//! and the key press that the pure core reads for a terminal and for Rendered Markdown. This
//! module is in the shell, because it reads GPUI's key event.

use gpui::KeyDownEvent;

use crate::keys::{KeyPress, Modifiers};

/// The key and the modifier keys of `event`, as `keys` and `markdown` in the pure core read
/// them.
pub(crate) fn pressed(event: &KeyDownEvent) -> KeyPress<'_> {
    let keystroke = &event.keystroke;
    KeyPress {
        key: &keystroke.key,
        modifiers: Modifiers {
            control: keystroke.modifiers.control,
            alt: keystroke.modifiers.alt,
            shift: keystroke.modifiers.shift,
            platform: keystroke.modifiers.platform,
        },
        character: keystroke.key_char.as_deref(),
    }
}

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
