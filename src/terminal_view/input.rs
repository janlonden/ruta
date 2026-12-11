//! Keys, pasted text and input methods in a terminal, and copying the selection. This module is
//! in the shell.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, KeyDownEvent, Pixels, Point,
    UTF16Selection, Window,
};

use super::TerminalView;
use crate::actions::{Copy, Paste};
use crate::command::Platform;
use crate::keys;
use crate::typing;

impl TerminalView {
    /// Sends the bytes of a key that types no text to the shell.
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A key in the search row's field belongs to the field.
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let press = typing::pressed(event);
        let mode = *self.pty.term().lock().mode();
        // A key the encoder leaves alone types text, and the input handler writes it.
        let option = crate::settings::config(cx).option_key;
        if let Some(bytes) = keys::encode(&press, mode, Platform::current(), option) {
            self.send_input(bytes, cx);
            cx.stop_propagation();
        }
    }

    /// Copies the selected text.
    pub(super) fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Writes the text of a selection with the mouse to the clipboard, and on Linux to the
    /// primary selection too (`docs/design.md`, Terminal features). A double click on an empty
    /// character cell or a triple click on an empty line selects no text, and the clipboard
    /// keeps what it has.
    pub(super) fn copy_selection(&self, cx: &mut Context<Self>) {
        let Some(text) = self.selected_text() else {
            return;
        };
        #[cfg(target_os = "linux")]
        cx.write_to_primary(ClipboardItem::new_string(text.clone()));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// The selected text, or `None` when the selection holds no text. alacritty ends a
    /// selection of lines with a line end, so a triple click on an empty line gives `"\n"`,
    /// and text of only line ends counts as no text (`docs/design.md`, Terminal features).
    fn selected_text(&self) -> Option<String> {
        let text = self.pty.term().lock().selection_to_string();
        text.filter(|text| {
            text.chars()
                .any(|character| !matches!(character, '\n' | '\r'))
        })
    }

    /// Sends the clipboard's text to the shell.
    pub(super) fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_text(&text, cx);
        }
    }

    /// Sends the primary selection's text to the shell, as a paste of the clipboard.
    #[cfg(target_os = "linux")]
    pub(super) fn paste_primary(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_primary().and_then(|item| item.text()) {
            self.paste_text(&text, cx);
        }
    }

    /// Sends `text` to the shell as pasted text, so bracketed paste mode applies.
    pub(crate) fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let mode = *self.pty.term().lock().mode();
        self.send_input(keys::paste(text, mode), cx);
    }
}

/// A terminal writes typed text from the input handler, so that dead keys and input methods
/// compose before the text reaches the shell. A terminal has no editable text of its own, so
/// most ranges are empty.
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked_text.is_empty()).then(|| 0..self.marked_text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_text.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text.clear();
        if !text.is_empty() {
            self.send_input(text.as_bytes().to_vec(), cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text = text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.cursor_bounds
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
