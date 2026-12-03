//! The task lists of Rendered Markdown. GPUI Kit fills a done task's checkbox with the link
//! color, so Ruta draws a list with a task list item itself: its own checkbox, and the text of
//! each item in a text view of Kit's (`docs/design.md`, Look). This module is in the shell, and
//! `markdown::task` in the pure core reads the list.

use gpui::{
    App, Div, Hsla, IntoElement, PathBuilder, SharedString, WeakEntity, Window, canvas, div, point,
    prelude::*, px,
};
use gpui_kit::base::text::{
    MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView, markdown_ast,
};

use super::MarkdownView;
use crate::look::{self, TASK_BOX_CORNER, TASK_BOX_GAP, TASK_CHECK, TEXT_LINE_THICKNESS};
use crate::markdown::task::{self, Marker};

/// The name of the node that holds a task list.
const TASKS: &str = "tasks";

/// Draws each list that has a task list item. Kit draws every other list.
pub(super) struct Tasks {
    /// The view whose style, plugins, links and images the text of each item takes.
    view: WeakEntity<MarkdownView>,
}

impl Tasks {
    pub(super) fn new(view: WeakEntity<MarkdownView>) -> Tasks {
        Tasks { view }
    }
}

/// A task list as drawing it needs it, made once while parsing, so drawing allocates nothing.
struct List {
    /// Where the list starts in the source, which keeps the text views of its items apart from
    /// another list's.
    start: usize,
    items: Vec<Item>,
    /// Whether a blank line stands between items or blocks, which puts the space between two
    /// paragraphs between them.
    spread: bool,
}

/// An item of a task list as drawing it needs it.
struct Item {
    marker: Marker,
    /// The bullet or the number of an item without a checkbox.
    label: SharedString,
    /// The Markdown of each block of the item's content, which a text view of its own draws,
    /// so Ruta sets the space between them.
    blocks: Vec<SharedString>,
    /// The item's text without its Markdown, whose first line names the item in a test.
    text: SharedString,
}

impl MarkdownPlugin for Tasks {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        TASKS
    }

    /// The parse of a file up to 4 KB runs on the main thread, and this one only reads the
    /// syntax tree.
    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let list = task::task_list(node, cx.source())?;
        let text = list.text();
        let start = cx.offset() + node.position().map_or(0, |position| position.start.offset);
        let items = list
            .items
            .into_iter()
            .map(|item| Item {
                label: match item.marker {
                    Marker::Open | Marker::Done => SharedString::default(),
                    Marker::Bullet => "•".into(),
                    Marker::Number(number) => format!("{number}.").into(),
                },
                marker: item.marker,
                blocks: item.blocks.into_iter().map(SharedString::from).collect(),
                text: item.text.into(),
            })
            .collect();
        Some(
            MarkdownNode::new(
                TASKS,
                List {
                    start,
                    items,
                    spread: list.spread,
                },
            )
            .text(text)
            .markdown(cx.node_source(node).unwrap_or_default().to_string()),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (Some(view), Some(list)) = (self.view.upgrade(), node.data::<List>()) else {
            return div().into_any_element();
        };
        let view = view.read(cx);
        let Some(styles) = view.look.as_ref() else {
            return div().into_any_element();
        };
        let dim = look::hsla(look::theme(cx).dim);
        let (line, side) = (look::markdown_line_height(cx), look::task_box_size(cx));
        let gap = if list.spread {
            look::markdown_paragraph_gap(cx)
        } else {
            look::markdown_item_gap(cx)
        };
        div()
            .id(("tasks", list.start))
            .flex()
            .flex_col()
            .gap(px(gap))
            .children(list.items.iter().enumerate().map(|(index, item)| {
                let style = match item.marker {
                    Marker::Done => styles.done.clone(),
                    Marker::Open | Marker::Bullet | Marker::Number(_) => styles.style.clone(),
                };
                let marker = match item.marker {
                    Marker::Open | Marker::Done => checkbox(item, side, dim),
                    Marker::Bullet | Marker::Number(_) => div()
                        .min_w(px(side))
                        .text_color(dim)
                        .child(item.label.clone()),
                };
                div()
                    .id(index)
                    .flex()
                    .items_start()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(line))
                            .items_center()
                            .mr(px(TASK_BOX_GAP))
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(gap))
                            .children(item.blocks.iter().enumerate().map(|(block, markdown)| {
                                view.text_view(
                                    TextView::markdown(block, markdown.clone()),
                                    style.clone(),
                                    self.view.clone(),
                                )
                            })),
                    )
            }))
            .into_any_element()
    }
}

/// The checkbox of `item`: a square of `side` pixels with a line in `color`, and a check in it
/// when the task is done. A terminal's mark is drawn the same way.
fn checkbox(item: &Item, side: f32, color: Hsla) -> Div {
    let text = item.text.clone();
    div()
        .flex_none()
        .size(px(side))
        .rounded(px(TASK_BOX_CORNER))
        .border(px(TEXT_LINE_THICKNESS))
        .border_color(color)
        .debug_selector(move || format!("task {}", text.lines().next().unwrap_or_default()))
        .when(item.marker == Marker::Done, |checkbox| {
            checkbox.child(check(color))
        })
}

/// The check of a done task, as wide as the inside of its checkbox. The app's font may lack a
/// check mark, so it is drawn as lines, as the window buttons are on Windows.
fn check(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let side = bounds.size.width;
            let [start, points @ ..] =
                TASK_CHECK.map(|(x, y)| bounds.origin + point(side * x, side * y));
            let mut path = PathBuilder::stroke(px(TEXT_LINE_THICKNESS));
            path.move_to(start);
            for to in points {
                path.line_to(to);
            }
            // A path that fails to build leaves the box without its check, and the item's
            // text is still dim.
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full()
}
