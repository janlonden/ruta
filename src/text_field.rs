//! The one-line text field of the rename field and of the queries of the palette and the file
//! search, from `docs/design.md`, section "Keyboard". This module is in the shell. The field is
//! GPUI Kit's `Input`, which has the caret, the selection, the clipboard, undo, input methods
//! and the word and line keys of a macOS or Linux text field.

use gpui::{App, Div, Entity, MouseButton, Window, prelude::*, px};
use gpui_kit::component::input::{self, Input, InputState};

use crate::actions::{Copy, Paste};
use crate::kit;
use crate::look;

/// A field that holds `text` and shows `placeholder` while it is empty. The design gives a
/// context menu only to the title row, the minimized bar and the sidebar, so Kit's
/// right-click menu is off.
pub(crate) fn new(
    text: &str,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    kit::follow_look(cx);
    let text = text.to_string();
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(text)
            .placeholder(placeholder)
            .context_menu(false)
    })
}

/// The element that draws the field, with no border, no padding and no focus ring, so it sits
/// in a row as plain text does. It is one line of a `div`'s text high, with that line height,
/// as the text of the rows around it (`docs/design.md`, Look).
pub(crate) fn input(state: &Entity<InputState>, window: &Window, cx: &mut App) -> Input {
    // Kit reads its colors and font from its own theme, and the font size or the config file
    // may change while the field is open.
    kit::follow_look(cx);
    // Kit's own height and line height stay 32 and 20 at every font size. Ruta's style applies
    // after Kit's.
    let line = px(look::text_line_height(window, cx));
    let input = Input::new(state)
        .appearance(false)
        .focus_bordered(false)
        .p_0()
        .text_size(px(look::font_size(cx)))
        .line_height(line);
    // Input's own `h` sets the height of a field of many lines only.
    Styled::h(input, line)
}

/// `element` around a field, with the menu bar's Copy and Paste acting on the field while it
/// has the keyboard. A right-click stops at the field, so the title row under the rename field
/// opens no menu.
pub(crate) fn with_field_events(element: Div) -> Div {
    element
        // Kit's field takes its own actions, which the focused element receives.
        .on_action(|_: &Copy, window, cx| window.dispatch_action(Box::new(input::Copy), cx))
        .on_action(|_: &Paste, window, cx| window.dispatch_action(Box::new(input::Paste), cx))
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}
