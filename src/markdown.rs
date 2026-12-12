//! The decisions of Rendered Markdown (`docs/design.md`, Rendered Markdown): which key scrolls
//! how far, which headings are large, and in its children, how frontmatter splits into keys
//! and values (`frontmatter`), which image shows its file (`image`), where a link leads
//! (`link`) and how a task list reads (`task`). This module is in the pure core, and
//! `markdown_view` in the shell draws the text.

use markdown::mdast::Node;

use crate::keys::{KeyPress, Modifiers};

pub(crate) mod frontmatter;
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

/// How a heading of Rendered Markdown stands apart from its prose (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heading {
    /// A heading of level 1, 2 or 3: larger than the prose and semibold.
    Large(LargeHeading),
    /// A heading of level 4, 5 or 6: the size of the prose, in medium weight and dim.
    Lower,
}

/// The level of a large heading, which sets its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LargeHeading {
    First,
    Second,
    Third,
}

/// The heading of `level`, which Markdown counts from 1 to 6. GPUI Kit never passes 0, and it
/// would be the first level.
#[must_use]
pub(crate) fn heading(level: u8) -> Heading {
    match level {
        0 | 1 => Heading::Large(LargeHeading::First),
        2 => Heading::Large(LargeHeading::Second),
        3 => Heading::Large(LargeHeading::Third),
        _ => Heading::Lower,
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
