//! The decisions of Rendered Markdown (`docs/design.md`, Rendered Markdown): which key scrolls
//! how far, and in its children, which image shows its file (`image`) and where a link leads
//! (`link`). This module is in the pure core, and `markdown_view` in the shell draws the text.

use crate::keys::{KeyPress, Modifiers};

mod image;
pub(crate) mod link;
mod url;

pub(crate) use image::{Image, image, path as image_path};

/// How a key scrolls Rendered Markdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scroll {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// How `press` scrolls, or `None` for a key that doesn't scroll.
pub(crate) fn scroll(press: &KeyPress) -> Option<Scroll> {
    let modifiers = press.modifiers;
    let cmd = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    if modifiers == cmd {
        return match press.key {
            "up" => Some(Scroll::Top),
            "down" => Some(Scroll::Bottom),
            _ => None,
        };
    }
    if modifiers != Modifiers::default() {
        return None;
    }
    match press.key {
        "up" => Some(Scroll::LineUp),
        "down" => Some(Scroll::LineDown),
        "pageup" => Some(Scroll::PageUp),
        "pagedown" | "space" => Some(Scroll::PageDown),
        "home" => Some(Scroll::Top),
        "end" => Some(Scroll::Bottom),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
