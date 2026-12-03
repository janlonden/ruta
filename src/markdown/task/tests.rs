//! Tests of how Rendered Markdown reads a list with a task list item.

use super::super::{nodes, syntax_tree};
use super::*;

/// The first list of the Markdown `source`, read as a task list.
fn read(source: &str) -> Option<TaskList> {
    let root = syntax_tree(source).unwrap();
    let list = nodes(&root)
        .into_iter()
        .find(|node| matches!(node, Node::List(_)))
        .unwrap();
    task_list(list, source)
}

/// An item with `marker` whose blocks are `blocks` and whose plain text is `text`.
fn item(marker: Marker, blocks: &[&str], text: &str) -> Item {
    Item {
        marker,
        blocks: blocks.iter().map(ToString::to_string).collect(),
        text: text.to_string(),
    }
}

#[test]
fn a_list_without_a_task_is_left_to_kit() {
    assert_eq!(read("- one\n- two\n"), None);
}

#[test]
fn each_task_is_open_or_done_and_keeps_its_inline_markdown() {
    let list = read("- [x] A **done** task\n- [ ] An [open](a.md) `task`\n").unwrap();
    assert_eq!(
        list.items,
        [
            item(Marker::Done, &["A **done** task"], "A done task"),
            item(Marker::Open, &["An [open](a.md) `task`"], "An open task"),
        ]
    );
    assert_eq!(list.text(), "A done task\nAn open task");
    assert_eq!(list.gap, Gap::Item);
}

#[test]
fn a_nested_list_loses_the_indent_of_its_item() {
    let list = read("- [ ] a\n  - [x] b\n    more\n").unwrap();
    assert_eq!(
        list.items,
        [item(Marker::Open, &["a", "- [x] b\n  more"], "a\nb\nmore")]
    );
}

#[test]
fn an_item_without_a_checkbox_keeps_its_bullet_or_its_number() {
    let bullets = read("* [ ] a\n* b\n").unwrap();
    assert_eq!(bullets.items[1].marker, Marker::Bullet);
    let numbers = read("3. [ ] a\n4. b\n").unwrap();
    assert_eq!(
        numbers
            .items
            .iter()
            .map(|item| item.marker)
            .collect::<Vec<_>>(),
        [Marker::Open, Marker::Number(4)]
    );
}

#[test]
fn the_continuation_of_an_ordered_item_loses_the_width_of_its_number() {
    let list = read("10. [ ] a\n    b\n\n    c\n").unwrap();
    assert_eq!(list.items[0].blocks, ["a\nb", "c"]);
    assert_eq!(list.gap, Gap::Paragraph);
}

#[test]
fn items_are_an_item_gap_apart_unless_a_blank_line_stands_between_them() {
    assert_eq!(read("- [ ] a\n- [ ] b\n").unwrap().gap, Gap::Item);
    assert_eq!(read("- [ ] a\n\n- [ ] b\n").unwrap().gap, Gap::Paragraph);
    assert_eq!(
        read("- [ ] a\n\n  more\n- [ ] b\n").unwrap().gap,
        Gap::Paragraph
    );
}

#[test]
fn an_item_without_a_checkbox_shows_a_bullet_or_its_number_and_a_task_shows_no_label() {
    let labels = [
        Marker::Open,
        Marker::Done,
        Marker::Bullet,
        Marker::Number(12),
    ]
    .map(Marker::label);
    assert_eq!(
        labels,
        [None, None, Some("•".to_string()), Some("12.".to_string())]
    );
}
