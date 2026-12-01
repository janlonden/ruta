//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown), drawn by GPUI Kit's
//! `TextView`. This module is in the shell.

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, FontWeight, IntoElement, Render, SharedString,
    StyleRefinement, Window, div, prelude::*, px, relative,
};
use gpui_kit::base::text::{MarkdownExtensions, TextView, TextViewState, TextViewStyle};
use gpui_kit::component::text::FrontmatterPlugin;

use crate::look::{self, LINE_HEIGHT, MARKDOWN_LINE_CELLS};

/// The Rendered Markdown of one file.
pub(crate) struct MarkdownView {
    /// Kit's parsed document, its selection and its scroll.
    state: Entity<TextViewState>,
    /// Made once, because the text view parses the file again when they change.
    extensions: MarkdownExtensions,
}

impl MarkdownView {
    /// Rendered Markdown of `text`, the source of a Markdown file.
    pub(crate) fn new(text: &str, cx: &mut Context<Self>) -> Self {
        MarkdownView {
            state: cx.new(|cx| TextViewState::markdown(text, cx)),
            // HTML shows as its source text, and YAML frontmatter as a list of its keys and
            // values (`docs/design.md`, Rendered Markdown).
            extensions: MarkdownExtensions::default()
                .frontmatter()
                .raw_html(false)
                .plugin(FrontmatterPlugin::new()),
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

    /// A click on a link does nothing yet. Ticket 03 opens the link from here.
    fn follow_link(_url: &SharedString, _: &ClickEvent, _: &mut Window, _: &mut App) {}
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
        div().size_full().child(
            TextView::new(&self.state)
                .style(style(cx))
                .markdown_extensions(self.extensions.clone())
                .scrollable(true)
                .selectable(true)
                .on_link_click(Self::follow_link)
                .line_height(relative(LINE_HEIGHT))
                .max_w(px(line_width)),
        )
    }
}
