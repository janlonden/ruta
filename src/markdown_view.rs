//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown), drawn by GPUI Kit's
//! `TextView`. This module is in the shell, and `markdown` in the pure core decides how a key
//! scrolls and which image shows its file.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, ImageCacheError, ImageSource, IntoElement,
    KeyDownEvent, ListOffset, Render, ScrollEvent, SharedString, SharedUri, StyleRefinement, Task,
    WeakEntity, Window, div, prelude::*, px, relative, rems,
};
use gpui_kit::base::TextSelectionLayer;
use gpui_kit::base::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, TextView, TextViewState, TextViewStyle, markdown_ast,
};
use gpui_kit::component::text::FrontmatterPlugin;

use crate::colors::Theme;
use crate::kit;
use crate::look::{
    self, CODE_BLOCK_PADDING_X, FRONTMATTER_KEY_GAP, INLINE_CODE_MIX, LARGE_HEADING_WEIGHT,
    LOWER_HEADING_WEIGHT, MARKDOWN_BAR_THICKNESS, MARKDOWN_BOX_CORNER, MARKDOWN_BOX_MIX,
    MARKDOWN_BOX_PADDING_X, MARKDOWN_BOX_PADDING_Y, MARKDOWN_FONT, MARKDOWN_LINE_HEIGHT,
    MARKDOWN_PADDING, PADDING, QUOTE_BAR_MIX, QUOTE_TEXT_MIX, RULE_MIX, RULE_SPACE, RULE_WIDTH,
    TABLE_HEAD_MIX, TABLE_HEAD_WEIGHT,
};
use crate::markdown::{self, Heading, Images, Scroll, link};
use crate::settings;
use crate::typing;

mod tasks;

/// The name of the node that holds the keys and values of YAML frontmatter.
const FRONTMATTER: &str = "frontmatter";

/// The name of the node that holds the alt text of an image that doesn't show.
const ALT_TEXT: &str = "alt-text";

/// The name of the node of a rule.
const RULE: &str = "rule";

/// The source of a rule, which copying a selection over it gives.
const RULE_SOURCE: &str = "---";

/// What the Rendered Markdown asks of the preview.
pub(crate) enum MarkdownEvent {
    /// A click on a link, as the link is written in the file.
    FollowLink(SharedString),
}

/// The Rendered Markdown of one file.
pub(crate) struct MarkdownView {
    /// Kit's parsed document, its selection and its scroll.
    state: Entity<TextViewState>,
    /// Made once, because the text view parses the file again when they change.
    extensions: MarkdownExtensions,
    /// The images that show a file, which `AltText` and the image source look up.
    images: Arc<Images>,
    /// The style of the last frame.
    look: Option<Look>,
    /// The search for the heading of the last `#heading` link.
    finding_heading: Task<()>,
    /// The scroll of the view of the file before it reloaded, until this view takes it.
    kept_scroll: Rc<Cell<Option<ListOffset>>>,
}

/// The style of the text view, kept until the look it comes from changes, because building
/// the style every frame repeats the same work.
struct Look {
    source: LookSource,
    style: TextViewStyle,
    /// The style of the text of a done task, which is dim.
    done: TextViewStyle,
}

/// What `Look` comes from: the colors, the appearance, the font and the font size.
#[derive(PartialEq)]
struct LookSource {
    theme: Theme,
    dark: bool,
    font_family: Arc<str>,
    font_fallbacks: Arc<Vec<String>>,
    font_size: f32,
}

impl LookSource {
    fn of(cx: &App) -> LookSource {
        let config = settings::config(cx);
        LookSource {
            theme: look::theme(cx).clone(),
            dark: look::is_dark(cx),
            font_family: config.font_family.clone(),
            font_fallbacks: config.font_fallbacks.clone(),
            font_size: look::font_size(cx),
        }
    }
}

impl Look {
    fn new(source: LookSource, window: &Window, cx: &App) -> Look {
        let style = style(window, cx);
        Look {
            source,
            done: style
                .clone()
                .with_foreground(look::hsla(look::theme(cx).dim)),
            style,
        }
    }
}

/// How far Rendered Markdown has scrolled, in pixels, as a test reads it.
#[cfg(all(test, unix))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollPosition {
    /// How far the page is below the top of the file.
    pub(crate) offset: f32,
    /// The largest `offset`, at the end of the file.
    pub(crate) end: f32,
    /// The height of the page.
    pub(crate) page: f32,
}

/// The block of Rendered Markdown at the top of the page, as a test reads it.
#[cfg(all(test, unix))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TopBlock {
    /// The block's index from the start of the file.
    pub(crate) index: usize,
    /// How far the block is scrolled past the top of the page, in pixels.
    pub(crate) past_top: f32,
}

impl EventEmitter<MarkdownEvent> for MarkdownView {}

impl MarkdownView {
    /// Rendered Markdown of `text`, the source of a Markdown file with `images`.
    pub(crate) fn new(text: &str, images: &Images, cx: &mut Context<Self>) -> Self {
        let images = Arc::new(images.clone());
        MarkdownView {
            state: cx.new(|cx| TextViewState::markdown(text, cx)),
            // HTML shows as its source text, and YAML frontmatter as a list of its keys and
            // values (`docs/design.md`, Rendered Markdown).
            extensions: MarkdownExtensions::default()
                .frontmatter()
                .raw_html(false)
                .plugin(Frontmatter)
                .plugin(Rule)
                .plugin(AltText {
                    images: images.clone(),
                })
                .plugin(tasks::Tasks::new(cx.weak_entity())),
            images,
            look: None,
            finding_heading: Task::ready(()),
            kept_scroll: Rc::default(),
        }
    }

    /// The block at the top of the page and how far it is scrolled past the top, which a view
    /// of the reloaded file keeps.
    pub(crate) fn scroll_top(&self, cx: &App) -> ListOffset {
        self.state.read(cx).list_state().logical_scroll_top()
    }

    /// Scrolls to `top` once Kit has listed the blocks of the file, as the view of the file
    /// before it reloaded was scrolled (`docs/design.md`, Sidebar).
    pub(crate) fn keep_scroll(&mut self, top: ListOffset, cx: &mut Context<Self>) {
        self.kept_scroll.set(Some(top));
        cx.notify();
    }

    /// An element that scrolls the text view to the kept scroll once Kit has listed the blocks
    /// of the file.
    fn scroll_keeper(&self, cx: &App) -> impl IntoElement + use<> {
        let list = self.state.read(cx).list_state().clone();
        let kept = self.kept_scroll.clone();
        kit::scroll_after_layout(move |_, _| {
            // A larger file is parsed in the background, and its blocks come later.
            if list.item_count() > 0
                && let Some(top) = kept.take()
            {
                list.scroll_to(top);
            }
        })
    }

    /// The focus handle that gives the Rendered Markdown the keyboard, so the copy key and
    /// the scroll keys reach it.
    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle().clone()
    }

    /// The text that the view shows, as copying all of it gives it.
    #[cfg(all(test, unix))]
    pub(crate) fn rendered_text(&self, cx: &App) -> String {
        self.state.read(cx).rendered_text().as_str().to_string()
    }

    /// How far the view has scrolled.
    #[cfg(all(test, unix))]
    pub(crate) fn scroll_position(&self, cx: &App) -> ScrollPosition {
        let list = self.state.read(cx).list_state();
        ScrollPosition {
            offset: -f32::from(list.scroll_px_offset_for_scrollbar().y),
            end: f32::from(list.max_offset_for_scrollbar().y),
            page: f32::from(list.viewport_bounds().size.height),
        }
    }

    /// The block at the top of the page.
    #[cfg(all(test, unix))]
    pub(crate) fn top_block(&self, cx: &App) -> TopBlock {
        let top = self.state.read(cx).list_state().logical_scroll_top();
        TopBlock {
            index: top.item_ix,
            past_top: f32::from(top.offset_in_item),
        }
    }

    /// The style for the look of now, made again only when it changed.
    fn look(&mut self, window: &Window, cx: &App) -> &Look {
        let source = LookSource::of(cx);
        let look = match self.look.take() {
            Some(look) if look.source == source => look,
            Some(_) | None => Look::new(source, window, cx),
        };
        self.look.insert(look)
    }

    /// `text_view` with `style` and with the plugins, the links and the images of the file, as
    /// the file's text view and the text of each task list item take them.
    fn text_view(
        &self,
        text_view: TextView,
        style: TextViewStyle,
        this: WeakEntity<Self>,
    ) -> TextView {
        text_view
            .style(style)
            // Kit takes the extensions by value every frame, so the clone copies their lists of
            // handlers. Kit's `TextView` has no way to keep them.
            .markdown_extensions(self.extensions.clone())
            .on_link_click(move |url, event, _, cx| {
                // Only the left button follows a link, as a click does elsewhere.
                if event.standard_click() {
                    // The update fails only once the view is gone.
                    this.update(cx, |_, cx| {
                        cx.emit(MarkdownEvent::FollowLink(url.clone()));
                    })
                    .ok();
                }
            })
            .link_tooltip(|url, window, cx| kit::tooltip(url.clone(), window, cx))
            .image_source({
                let images = self.images.clone();
                move |url| image_source(url, &images)
            })
            .line_height(relative(MARKDOWN_LINE_HEIGHT))
    }

    /// `text_view` for a block of a task list item, in the style of the prose, or in the dim
    /// style of a done task's text when `done`. `None` before the view's first frame, which
    /// makes the style.
    fn item_text_view(
        &self,
        text_view: TextView,
        done: bool,
        this: WeakEntity<Self>,
    ) -> Option<TextView> {
        let look = self.look.as_ref()?;
        let style = if done { &look.done } else { &look.style };
        Some(self.text_view(text_view, style.clone(), this))
    }

    /// Scrolls by the key of `event`, when it is one of the scroll keys.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(scroll) = markdown::scroll(&typing::pressed(event)) else {
            return;
        };
        let list = self.state.read(cx).list_state().clone();
        let line = px(look::markdown_line_height(cx));
        let page = list.viewport_bounds().size.height;
        match scroll {
            Scroll::LineUp => list.scroll_by(-line),
            Scroll::LineDown => list.scroll_by(line),
            Scroll::PageUp => list.scroll_by(-page),
            Scroll::PageDown => list.scroll_by(page),
            Scroll::Top => list.scroll_to(ListOffset::default()),
            Scroll::Bottom => list.scroll_to_end(),
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Scrolls by the wheel beside the text, as far as the wheel scrolls over it. Kit's list
    /// takes the wheel only over itself, and the text has space at each side.
    fn wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.state.read(cx).list_state().clone();
        // Kit's text view counts a line of the wheel this way.
        list.scroll_by(-event.delta.pixel_delta(window.line_height()).y);
        cx.notify();
    }

    /// Scrolls the heading that `anchor` names to the top, and does nothing when no heading has
    /// that anchor. The search parses the file again, so it runs in the background.
    pub(crate) fn scroll_to_heading(&mut self, anchor: &str, cx: &mut Context<Self>) {
        let rendered = self.state.read(cx).rendered_text();
        let source = rendered.source().to_string();
        let anchor = anchor.to_string();
        self.finding_heading = cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { link::heading(&source, &anchor) })
                .await;
            let Some(range) = found.and_then(|source| rendered.range_for_source(source)) else {
                return;
            };
            // The update fails only once the view is gone, and then nothing shows the heading.
            this.update(cx, |this, cx| {
                this.state.update(cx, |state, cx| {
                    // Kit scrolls a block below the page to the page's bottom edge, and a block
                    // above it to the top, so the scroll starts from the end.
                    state.list_state().scroll_to_end();
                    // An error means the range isn't in the text any more, because the text
                    // changed, and then there is no heading to show.
                    state.reveal_range(range, cx).ok();
                });
            })
            .ok();
        });
    }
}

/// Puts the alt text in place of a remote image and of a missing one, so opening a file never
/// reaches the network (`docs/design.md`, Rendered Markdown). Kit's `TextView` draws a local
/// image itself, and draws nothing for an image that fails to load.
struct AltText {
    images: Arc<Images>,
}

impl MarkdownPlugin for AltText {
    fn name(&self) -> &str {
        ALT_TEXT
    }

    /// The parse of a file up to 4 KB runs on the main thread, so it only looks up the images
    /// that the preview found on the disk while the file loaded.
    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        // Every node of the markdown crate's Node but the two images is left to GPUI Kit.
        #[allow(clippy::wildcard_enum_match_arm)]
        let (url, alt) = match node {
            markdown_ast::Node::Image(image) => (image.url.as_str(), &image.alt),
            markdown_ast::Node::ImageReference(reference) => (
                self.images.definition(&reference.identifier)?,
                &reference.alt,
            ),
            _ => return None,
        };
        self.images
            .file(url)
            .is_none()
            .then(|| MarkdownNode::new(ALT_TEXT, ()).text(alt.clone()))
    }

    /// `None` draws the node's text in the paragraph's style.
    fn render_inline(
        &self,
        _: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        None
    }
}

/// The source of the image at `url`: the file that the preview found for it. `AltText` puts
/// the alt text in place of every other image, so the fallback loads nothing and is only there
/// for an image that Kit's parse finds and Ruta's doesn't.
fn image_source(url: &SharedUri, images: &Images) -> ImageSource {
    images.file(url).map_or_else(
        || {
            ImageSource::Custom(Arc::new(|_, _| {
                Some(Err(ImageCacheError::Asset("a remote image".into())))
            }))
        },
        |path| ImageSource::from(path.clone()),
    )
}

/// YAML frontmatter as a list of its keys and values. Kit's frontmatter plugin reads a plain
/// value, and folds a `>-` or `|-` block. It declines the whole frontmatter for one value it
/// can't read, such as a list or a quoted value, so Ruta asks it for each entry alone and shows
/// the source text of a declined value. Kit's own renderer draws the keys at a larger size on
/// a gray column, and the design draws them at the size of the prose (`docs/design.md`, Look).
struct Frontmatter;

/// The keys and values of YAML frontmatter, split once while parsing, so drawing them
/// allocates nothing.
struct Entries(Vec<(SharedString, SharedString)>);

impl MarkdownPlugin for Frontmatter {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        FRONTMATTER
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Yaml(yaml) = node else {
            return None;
        };
        let entries: Vec<(SharedString, SharedString)> =
            markdown::frontmatter::entries(&yaml.value)
                .into_iter()
                .map(|entry| {
                    let value = kit_value(&entry.source, cx).unwrap_or(entry.value);
                    (entry.key.into(), value.into())
                })
                .collect();
        if entries.is_empty() {
            return None;
        }
        let text = entries
            .iter()
            .map(|(key, value)| format!("{key}: {value}"))
            .collect::<Vec<_>>()
            .join("\n");
        Some(
            MarkdownNode::new(FRONTMATTER, Entries(entries))
                .text(text)
                .markdown(cx.node_source(node).unwrap_or(&yaml.value).to_string()),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = look::theme(cx);
        let dim = look::hsla(theme.dim);
        let entries = node
            .data::<Entries>()
            .map_or_default(|entries| entries.0.as_slice());
        // Each column of the grid is as wide as its widest text, up to an equal share of the
        // room, so the keys take the width of the longest key and a long value wraps in the
        // rest. A key and its value share a row of the grid, so they stay level.
        div()
            .grid()
            .grid_cols_max_content(2)
            .gap_x(px(FRONTMATTER_KEY_GAP))
            .px(px(MARKDOWN_BOX_PADDING_X))
            .py(px(MARKDOWN_BOX_PADDING_Y))
            .rounded(px(MARKDOWN_BOX_CORNER))
            .bg(look::text_mix(theme, MARKDOWN_BOX_MIX))
            .text_size(px(look::frontmatter_size(cx)))
            .children(
                entries
                    .iter()
                    .enumerate()
                    .flat_map(|(index, (key, value))| {
                        [
                            frontmatter_cell("key", index, key).text_color(dim),
                            frontmatter_cell("value", index, value),
                        ]
                    }),
            )
    }
}

/// The value of the one entry of frontmatter whose lines are `source`, as Kit's frontmatter
/// plugin reads it, or `None` when it declines it.
fn kit_value(source: &str, cx: &MarkdownParseContext<'_>) -> Option<String> {
    let node = markdown_ast::Node::Yaml(markdown_ast::Yaml {
        value: source.to_string(),
        position: None,
    });
    let parsed = FrontmatterPlugin::new().parse(&node, cx)?;
    // Kit's node has `key: value` as its text, and keeps its data private. Kit reads only a
    // key of letters, digits, `-` and `_`, so the first `: ` ends the key.
    let (_, value) = parsed.as_text().split_once(": ")?;
    Some(value.to_string())
}

/// The cell of the frontmatter that holds `text`, the key or the value of the entry at `index`.
/// `part` names the cell for the tests.
fn frontmatter_cell(part: &'static str, index: usize, text: &SharedString) -> gpui::Div {
    div()
        .min_w_0()
        .debug_selector(move || format!("frontmatter-{part}-{index}"))
        .child(text.clone())
}

/// A rule as a short bar in the middle of the sheet, in place of Kit's hairline, because no
/// hairline is drawn anywhere (`docs/design.md`, Look).
struct Rule;

impl MarkdownPlugin for Rule {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        RULE
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        matches!(node, markdown_ast::Node::ThematicBreak(_))
            .then(|| MarkdownNode::new(RULE, ()).markdown(RULE_SOURCE.to_string()))
    }

    fn render(&self, _: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div().flex().justify_center().py(px(RULE_SPACE)).child(
            div()
                .w(px(RULE_WIDTH))
                .h(px(MARKDOWN_BAR_THICKNESS))
                .rounded(px(MARKDOWN_BAR_THICKNESS / 2.))
                .bg(look::text_mix(look::theme(cx), RULE_MIX)),
        )
    }
}

/// The colors and sizes of Rendered Markdown, from the config file's colors and the font size
/// (`docs/design.md`, Look). No hairline is drawn anywhere, so each line that Kit draws takes
/// the color of the box it lies on.
fn style(window: &Window, cx: &App) -> TextViewStyle {
    let theme = look::theme(cx);
    let background = theme.terminal_background;
    let window_background = look::hsla(theme.window_background);
    let foreground = look::hsla(theme.foreground);
    let dim = look::hsla(theme.dim);
    let body = look::markdown_body_size(cx);
    TextViewStyle::default()
        .with_foreground(foreground)
        .with_muted_foreground(dim)
        .with_link(look::hsla(theme.accent))
        .with_selection(look::selected_text(theme, background))
        .with_code_background(window_background)
        // Kit draws the line under each row of a table in this color and takes no other
        // color for it, so it is the table's own background and no line shows. The code block
        // and the quote set their own, and a rule is Ruta's own.
        .with_border(look::text_mix(theme, MARKDOWN_BOX_MIX))
        .with_inline_code(gpui::HighlightStyle {
            background_color: Some(look::text_mix(theme, INLINE_CODE_MIX)),
            ..Default::default()
        })
        // Code names the one font here, because Kit's theme may hold another. On Linux and
        // Windows Kit replaces a family with the name of its own default by a guess it makes
        // once per process, from the fonts of the first app that asks.
        .with_inline_code_style(
            StyleRefinement::default()
                .font_family(look::font_family(cx))
                .text_size(px(look::inline_code_size(cx))),
        )
        // Kit's own label names the language in the top right corner, and Kit's top padding
        // makes room for it only in a block that has a language, so `pt` stays unset. The code
        // keeps the label's distance from the block's sides.
        .with_code_block(
            StyleRefinement::default()
                .font_family(look::font_family(cx))
                .rounded(px(MARKDOWN_BOX_CORNER))
                .border_color(window_background)
                .px(px(CODE_BLOCK_PADDING_X)),
        )
        // The paragraphs of a quote take its text color.
        .with_blockquote_style(
            StyleRefinement::default()
                .border_l(px(MARKDOWN_BAR_THICKNESS))
                .border_color(look::text_mix(theme, QUOTE_BAR_MIX))
                .text_color(look::text_mix(theme, QUOTE_TEXT_MIX))
                .pl(px(MARKDOWN_BOX_PADDING_X)),
        )
        .with_table(
            StyleRefinement::default()
                .bg(look::text_mix(theme, MARKDOWN_BOX_MIX))
                // Without Kit's frame the head row's background reaches the table's edge.
                .border_0()
                .rounded(px(MARKDOWN_BOX_CORNER)),
        )
        // Kit draws a line under the head row and between the cells in these colors. A
        // transparent line shows the row's own background.
        .with_table_head(
            StyleRefinement::default()
                .bg(look::text_mix(theme, TABLE_HEAD_MIX))
                .border_color(gpui::transparent_black())
                .text_color(dim)
                .font_weight(TABLE_HEAD_WEIGHT),
        )
        .with_table_cell(
            StyleRefinement::default()
                .border_color(gpui::transparent_black())
                .px(px(MARKDOWN_BOX_PADDING_X))
                .py(px(MARKDOWN_BOX_PADDING_Y)),
        )
        // Kit takes the gap in rems, and Ruta leaves the rem at GPUI's size.
        .with_paragraph_gap(rems(
            look::markdown_paragraph_gap(cx) / f32::from(window.rem_size()),
        ))
        .with_heading(move |level| {
            let heading = markdown::heading(level);
            // The lower headings stand apart from the prose by weight and color, not size.
            let (weight, color) = match heading {
                Heading::Large(_) => (LARGE_HEADING_WEIGHT, foreground),
                Heading::Lower => (LOWER_HEADING_WEIGHT, dim),
            };
            StyleRefinement::default()
                .text_size(px(body * look::markdown_heading_scale(heading)))
                .font_weight(weight)
                .text_color(color)
        })
        .with_dark(look::is_dark(cx))
}

impl Render for MarkdownView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = self.look(window, cx).style.clone();
        div()
            .size_full()
            // The preview's body lies inside the sheet already.
            .px(px(MARKDOWN_PADDING - PADDING))
            // Kit draws the prose in the font and at the size of the element around its text
            // view, and code in the one font that `style` names.
            .font_family(MARKDOWN_FONT)
            .text_size(px(look::markdown_body_size(cx)))
            .debug_selector(|| "markdown".into())
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(Self::wheel))
            // The mouse selects text in Kit's text view only under a selection layer, and
            // no other view of the window needs one.
            .child(TextSelectionLayer)
            .child(self.scroll_keeper(cx))
            .child(
                div()
                    .size_full()
                    .debug_selector(|| "markdown-text".into())
                    .child(
                        self.text_view(TextView::new(&self.state), style, cx.weak_entity())
                            .scrollable(true)
                            .selectable(true),
                    ),
            )
    }
}
