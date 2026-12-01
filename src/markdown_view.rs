//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown), drawn by GPUI Kit's
//! `TextView`. This module is in the shell, and `markdown` in the pure core decides how a key
//! scrolls and which image shows its file.

use std::path::Path;
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, FontWeight, ImageCacheError, ImageSource,
    IntoElement, KeyDownEvent, ListOffset, Render, SharedString, SharedUri, StyleRefinement,
    Window, div, prelude::*, px, relative,
};
use gpui_kit::base::TextSelectionLayer;
use gpui_kit::base::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, TextView, TextViewState, TextViewStyle, markdown_ast,
};
use gpui_kit::component::text::FrontmatterPlugin;

use crate::keys::{KeyPress, Modifiers};
use crate::look::{self, LINE_HEIGHT, MARKDOWN_LINE_CELLS, PREVIEW_NAME_GAP};
use crate::markdown::{self, Image, Scroll};

/// The name of the node that Kit's frontmatter plugin parses.
const FRONTMATTER: &str = "frontmatter";

/// The name of the node that holds the alt text of an image that doesn't show.
const ALT_TEXT: &str = "alt-text";

/// The Rendered Markdown of one file.
pub(crate) struct MarkdownView {
    /// Kit's parsed document, its selection and its scroll.
    state: Entity<TextViewState>,
    /// Made once, because the text view parses the file again when they change.
    extensions: MarkdownExtensions,
    /// The Markdown file's folder, which a relative image path resolves against.
    folder: Arc<Path>,
}

impl MarkdownView {
    /// Rendered Markdown of `text`, the source of the Markdown file at `path`.
    pub(crate) fn new(text: &str, path: &Path, cx: &mut Context<Self>) -> Self {
        let folder: Arc<Path> = path.parent().unwrap_or(Path::new("")).into();
        MarkdownView {
            state: cx.new(|cx| TextViewState::markdown(text, cx)),
            // HTML shows as its source text, and YAML frontmatter as a list of its keys and
            // values (`docs/design.md`, Rendered Markdown).
            extensions: MarkdownExtensions::default()
                .frontmatter()
                .raw_html(false)
                .plugin(FrontmatterPlugin::new())
                .block_renderer(FRONTMATTER, frontmatter)
                .plugin(AltText {
                    folder: folder.clone(),
                }),
            folder,
        }
    }

    /// The focus handle that gives the Rendered Markdown the keyboard, so the copy key and
    /// the scroll keys reach it.
    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle().clone()
    }

    /// The text that the view shows, as copying all of it gives it.
    #[cfg(test)]
    pub(crate) fn rendered_text(&self, cx: &App) -> String {
        self.state.read(cx).rendered_text().as_str().to_string()
    }

    /// How far the view has scrolled, how far it can scroll and the height of its page.
    #[cfg(test)]
    pub(crate) fn scroll(&self, cx: &App) -> (f32, f32, f32) {
        let list = self.state.read(cx).list_state();
        (
            -f32::from(list.scroll_px_offset_for_scrollbar().y),
            f32::from(list.max_offset_for_scrollbar().y),
            f32::from(list.viewport_bounds().size.height),
        )
    }

    /// Scrolls by the key of `event`, when it is one of the scroll keys.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let press = KeyPress {
            key: &keystroke.key,
            modifiers: Modifiers {
                control: keystroke.modifiers.control,
                alt: keystroke.modifiers.alt,
                shift: keystroke.modifiers.shift,
                platform: keystroke.modifiers.platform,
            },
        };
        let Some(scroll) = markdown::scroll(&press) else {
            return;
        };
        let list = self.state.read(cx).list_state().clone();
        let line = px(look::font_size(cx) * LINE_HEIGHT);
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

    /// A click on a link does nothing yet. Without a handler Kit would hand every link to the
    /// system, relative paths too. Ticket 03 of `rendered-markdown` opens the link from here.
    fn follow_link(_url: &SharedString, _: &ClickEvent, _: &mut Window, _: &mut App) {}
}

/// Puts the alt text in place of a remote image and of a missing one, so opening a file never
/// reaches the network (`docs/design.md`, Rendered Markdown). Kit's `TextView` draws a local
/// image itself, and draws nothing for an image that fails to load.
struct AltText {
    folder: Arc<Path>,
}

impl MarkdownPlugin for AltText {
    fn name(&self) -> &str {
        ALT_TEXT
    }

    /// The parse of a file up to 4 KB runs on the main thread, and checks the disk there for
    /// each local image. A check of one path takes microseconds.
    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Image(image) = node else {
            return None;
        };
        match markdown::image(&image.url, &self.folder, Path::is_file) {
            Image::File(_) => None,
            Image::Remote | Image::Missing => {
                Some(MarkdownNode::new(ALT_TEXT, ()).text(image.alt.clone()))
            }
        }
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

/// The source of the image at `url`: its file, resolved against `folder`. A remote image
/// reaches this only through a reference (`![alt][name]`), which `AltText` can't see, and it
/// loads nothing.
fn image_source(url: &SharedUri, folder: &Path) -> ImageSource {
    markdown::image_path(url, folder).map_or_else(
        || {
            ImageSource::Custom(Arc::new(|_, _| {
                Some(Err(ImageCacheError::Asset("a remote image".into())))
            }))
        },
        ImageSource::from,
    )
}

/// The keys and values of YAML frontmatter, from the text of the node that Kit's frontmatter
/// plugin parses, one `key: value` per line. Kit's own renderer draws the keys at a larger size
/// on a gray column, and the design has one font at one size (`docs/design.md`, Look).
fn frontmatter(node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let dim = look::hsla(look::theme(cx).dim);
    div()
        .flex()
        .flex_col()
        .children(node.as_text().lines().map(move |line| {
            let (key, value) = line.split_once(": ").unwrap_or((line, ""));
            div()
                .flex()
                .gap(px(PREVIEW_NAME_GAP))
                .child(div().flex_none().text_color(dim).child(key.to_string()))
                .child(div().min_w_0().child(value.to_string()))
        }))
}

/// The colors and heading sizes of Rendered Markdown, from the config file's colors and the
/// font size (`docs/design.md`, Look). Borders take the preview's background, because no
/// hairline is drawn anywhere.
fn style(cx: &App) -> TextViewStyle {
    let theme = look::theme(cx);
    let background = theme.terminal_background;
    let code_background = look::selection(theme, background);
    let foreground = look::hsla(theme.foreground);
    let sizes: [f32; 6] =
        std::array::from_fn(|index| look::markdown_heading_size(index as u8 + 1, cx));
    TextViewStyle::default()
        .with_foreground(foreground)
        .with_muted_foreground(look::hsla(theme.dim))
        .with_link(look::hsla(theme.accent))
        .with_selection(look::selected_text(theme, background))
        .with_code_background(code_background)
        .with_border(look::hsla(background))
        .with_inline_code(gpui::HighlightStyle {
            background_color: Some(code_background),
            ..Default::default()
        })
        // Kit draws inline code at 0.875 times the font size, and the design has one size.
        .with_inline_code_style(StyleRefinement::default().text_size(px(look::font_size(cx))))
        .with_heading(move |level| {
            let size = sizes[usize::from(level.clamp(1, 6)) - 1];
            StyleRefinement::default()
                .text_size(px(size))
                .font_weight(FontWeight::MEDIUM)
                .text_color(foreground)
        })
        .with_dark(look::is_dark(cx))
}

impl Render for MarkdownView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line_width =
            look::text_width("0", FontWeight::NORMAL, window, cx) * MARKDOWN_LINE_CELLS;
        div()
            .size_full()
            .debug_selector(|| "markdown".into())
            .on_key_down(cx.listener(Self::key_down))
            // The mouse selects text in Kit's text view only under a selection layer, and
            // no other view of the window needs one.
            .child(TextSelectionLayer)
            // The cap is on the text view's container, because an image in the text scales
            // down to the container's width.
            .child(
                div().size_full().max_w(px(line_width)).child(
                    TextView::new(&self.state)
                        .style(style(cx))
                        .markdown_extensions(self.extensions.clone())
                        .scrollable(true)
                        .selectable(true)
                        .on_link_click(Self::follow_link)
                        .image_source({
                            let folder = self.folder.clone();
                            move |url| image_source(url, &folder)
                        })
                        .line_height(relative(LINE_HEIGHT)),
                ),
            )
    }
}
