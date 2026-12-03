//! The decisions of Rendered Markdown (`docs/design.md`, Rendered Markdown): which key scrolls
//! how far, and in its children, which image shows its file (`image`), where a link leads
//! (`link`) and how a task list reads (`task`). This module is in the pure core, and
//! `markdown_view` in the shell draws the text.

use markdown::mdast::Node;

use crate::keys::{KeyPress, Modifiers};

mod image;
pub(crate) mod link;
pub(crate) mod task;
mod url;

pub(crate) use image::Images;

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

/// The syntax tree of the Markdown `source`, read as Rendered Markdown reads it: GitHub's
/// Markdown with frontmatter.
fn syntax_tree(source: &str) -> Option<Node> {
    let mut options = markdown::ParseOptions::gfm();
    // Rendered Markdown reads frontmatter, so its fences aren't a heading's underline.
    options.constructs.frontmatter = true;
    markdown::to_mdast(source, &options).ok()
}

/// `node` and every node under it, in the order of the source.
fn nodes(node: &Node) -> Vec<&Node> {
    std::iter::once(node)
        .chain(node.children().into_iter().flatten().flat_map(nodes))
        .collect()
}

#[cfg(test)]
mod tests;
