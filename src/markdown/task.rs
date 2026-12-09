//! How Rendered Markdown reads a list with a task list item, which Ruta draws itself so that
//! the checkbox matches the app (`docs/design.md`, Look). This module is in the pure core.

use markdown::mdast::{List, ListItem, Node};

/// A list with at least one task list item.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TaskList {
    /// The items, in the order of the source.
    pub(crate) items: Vec<Item>,
    /// The space between two items and between two blocks of an item.
    pub(crate) gap: Gap,
}

/// The space between two items of a task list and between two blocks of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gap {
    /// The space between two items of any other list, when no blank line stands between them.
    Item,
    /// The space between two paragraphs, when a blank line stands between two items or two
    /// blocks of an item.
    Paragraph,
}

/// One item of a task list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    /// What stands before the item's text.
    pub(crate) marker: Marker,
    /// The blocks of the item's content, such as a paragraph and a nested list, each as
    /// Markdown of its own without the list's marker and the indent of its lines, so a nested
    /// list reads as a list.
    pub(crate) blocks: Vec<String>,
    /// The item's text without its Markdown, as copying it gives it.
    pub(crate) text: String,
}

/// What stands before the text of an item of a task list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marker {
    /// An empty checkbox: a task that is still to do.
    Open,
    /// A checkbox with a check: a task that is done.
    Done,
    /// The bullet of an item without a checkbox in a bulleted list.
    Bullet,
    /// The number of an item without a checkbox in an ordered list.
    Number(u32),
}

impl Marker {
    /// The text before an item without a checkbox: a bullet, or the item's number and a period.
    /// `None` for a task, which has a checkbox in its place.
    #[must_use]
    pub(crate) fn label(self) -> Option<String> {
        match self {
            Marker::Open | Marker::Done => None,
            Marker::Bullet => Some("•".to_string()),
            Marker::Number(number) => Some(format!("{number}.")),
        }
    }
}

impl TaskList {
    /// The text of the items without their Markdown, one item after the other.
    pub(crate) fn text(&self) -> String {
        self.items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The task list that `node` is, read from the Markdown `source` that its positions count in,
/// or `None` when `node` isn't a list or none of its items is a task.
pub(crate) fn task_list(node: &Node, source: &str) -> Option<TaskList> {
    let Node::List(list) = node else {
        return None;
    };
    // A list holds only list items, but the markdown crate's Node doesn't say so.
    #[allow(clippy::wildcard_enum_match_arm)]
    let items: Vec<&ListItem> = list
        .children
        .iter()
        .filter_map(|child| match child {
            Node::ListItem(item) => Some(item),
            _ => None,
        })
        .collect();
    if items.iter().all(|item| item.checked.is_none()) {
        return None;
    }
    Some(TaskList {
        gap: if list.spread || items.iter().any(|item| item.spread) {
            Gap::Paragraph
        } else {
            Gap::Item
        },
        items: items
            .iter()
            .zip(0..)
            .map(|(item, index)| Item {
                marker: marker(list, item, index),
                blocks: blocks(item, source),
                text: item
                    .children
                    .iter()
                    .map(plain_text)
                    .collect::<Vec<_>>()
                    .join("\n"),
            })
            .collect(),
    })
}

/// The marker of `item`, the item at `index` of `list`.
fn marker(list: &List, item: &ListItem, index: u32) -> Marker {
    match (item.checked, list.ordered) {
        (Some(true), _) => Marker::Done,
        (Some(false), _) => Marker::Open,
        (None, false) => Marker::Bullet,
        (None, true) => Marker::Number(list.start.unwrap_or(1) + index),
    }
}

/// The Markdown of each block of `item`: its source, with the indent of the item's content
/// taken off each line after the first.
fn blocks(item: &ListItem, source: &str) -> Vec<String> {
    let indent = item.position.as_ref().map_or(0, |position| {
        content_indent(&source[position.start.offset..], position.start.column)
    });
    item.children
        .iter()
        .filter_map(|child| {
            let position = child.position()?;
            let text = source.get(position.start.offset..position.end.offset)?;
            let mut lines = text.split('\n');
            let first = lines.next().unwrap_or_default();
            Some(
                std::iter::once(first)
                    .chain(lines.map(|line| without_indent(line, indent)))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })
        .collect()
}

/// The column, counted from 0, where the content of the item that starts at the start of
/// `item` in column `column`, counted from 1, begins: after the list's marker and the 1 to 4
/// spaces that follow it, as `CommonMark` counts it.
fn content_indent(item: &str, column: usize) -> usize {
    let marker = item
        .find(|character: char| !character.is_ascii_digit())
        .map_or(item.len(), |end| end + 1);
    let spaces = item[marker.min(item.len())..]
        .chars()
        .take_while(|&character| character == ' ')
        .count();
    let spaces = if (1..=4).contains(&spaces) { spaces } else { 1 };
    column - 1 + marker + spaces
}

/// `line` without up to `indent` spaces at its start. A lazy continuation line has fewer.
fn without_indent(line: &str, indent: usize) -> &str {
    let spaces = line
        .bytes()
        .take(indent)
        .take_while(|&byte| byte == b' ')
        .count();
    &line[spaces..]
}

/// The text of `node` without its Markdown, with a line for each block in it.
// Every node of the markdown crate's Node but the three that hold blocks prints as its text.
#[allow(clippy::wildcard_enum_match_arm)]
fn plain_text(node: &Node) -> String {
    match node {
        Node::List(_) | Node::ListItem(_) | Node::Blockquote(_) => node
            .children()
            .into_iter()
            .flatten()
            .map(plain_text)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => node.to_string(),
    }
}

#[cfg(test)]
mod tests;
