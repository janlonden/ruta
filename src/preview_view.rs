//! The preview on its sheet over the window: a file's text with highlighting, Rendered Markdown,
//! an image, or a change's unified diff. This module is in the shell. `preview_content` holds
//! what the preview shows, and this view draws it: GPUI Kit draws the read-only editor and the
//! diff, `markdown_view` draws Rendered Markdown, and GPUI's `img` draws images. The Search row
//! of a text drives the search of Kit's editor.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    ImgResourceLoader, IntoElement, ListOffset, MouseButton, MouseDownEvent, ObjectFit, Render,
    Resource, SMOOTH_SVG_SCALE_FACTOR, SharedString, Subscription, Window, container_query, div,
    img, prelude::*, px,
};
use gpui_kit::base::{ElementExt, TextSelectionLayer};
use gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffState};
use gpui_kit::component::input::{self, Editor, EditorState, Enter, GutterStyle};

use crate::actions::{
    self, ClosePreview, PREVIEW_CONTEXT, SIDEBAR_CONTEXT, ToggleMarkdownSource,
    ToggleSideBySideDiff,
};
use crate::command::Command;
use crate::config::KeyLabel;
use crate::kit;
use crate::look::parts::controls::{self, SegmentsHeight};
use crate::look::{
    self, BAR_GAP, BOX_SPACING, Button, ButtonWeight, FILE_NAME_WEIGHT, Icon,
    KIT_EDITOR_GUTTER_PADDING, KIT_EDITOR_PADDING_X, PADDING, ROW_GAP,
};
use crate::markdown_view::{MarkdownEvent, MarkdownView};
#[cfg(all(test, unix))]
use crate::markdown_view::{ScrollPosition, TopBlock};
use crate::position::Position;
use crate::preview::{
    self, BodyChange, Close, DiffForm, Find, FooterFit, ImageSize, MarkdownForm, Place, Preview,
    Search, SheetFit, Switch,
};
use crate::preview_content::{self, ContentEvent, PreviewContent};
use crate::search;
use crate::search_row::SearchRow;
use crate::settings;
use crate::sidebar::Target;

mod mark;

use mark::Mark;
#[cfg(all(test, unix))]
pub(crate) use mark::MarkedLine;

/// What the field of the preview's Search row shows while it is empty.
const SEARCH_PLACEHOLDER: &str = "Find in the file";

/// What the preview asks of the window.
pub(crate) enum PreviewEvent {
    Close,
    /// A button in the header or the footer runs this command on the preview's file, wherever
    /// the keyboard is.
    Run(Command),
    /// A link in Rendered Markdown leads to this folder, which opens in the file manager
    /// (`docs/design.md`, Rendered Markdown).
    OpenFolder(PathBuf),
}

/// The preview over the window or beside it.
pub(crate) struct PreviewView {
    content: Entity<PreviewContent>,
    body: Body,
    /// Where the window shows it, when the window has room for the panel beside the grid.
    place: Place,
    /// Where the window shows it now, which the window sets each time it draws.
    shown_place: Place,
    focus_handle: FocusHandle,
    _content_events: Subscription,
}

/// The name of Markdown in Kit's highlighter, for `.md` and `.markdown` files alike.
const MARKDOWN_LANGUAGE: &str = "markdown";

/// What the preview's body draws, made from the content each time its `BodyChange` asks for
/// another view.
enum Body {
    /// The file or the diff loads.
    Loading,
    /// Why there is nothing to show.
    Message(SharedString),
    Image(Arc<Path>),
    Text(TextBody),
    Rendered(Entity<MarkdownView>),
    Diff(Entity<DiffState>),
}

/// A text, the source of a Markdown file, or a diff that Kit can't read. The mark and the
/// Search row belong to the text, so they go with it.
struct TextBody {
    editor: Entity<EditorState>,
    /// The line that a link named.
    mark: Option<Mark>,
    /// The Search row, while it is open.
    search_row: Option<SearchRow>,
}

impl EventEmitter<PreviewEvent> for PreviewView {}

impl PreviewView {
    /// A preview of `target` that loads in the background, and marks the line of `at` once it
    /// shows the text.
    pub(crate) fn new(
        target: Target,
        at: Option<Position>,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        kit::follow_look(cx);
        let content =
            cx.new(|cx| PreviewContent::new(target, at, root, preview_content::SETTLE, cx));
        let content_events = cx.subscribe_in(&content, window, Self::follow_content);
        PreviewView {
            content,
            body: Body::Loading,
            place: settings::preview_place(cx),
            shown_place: settings::preview_place(cx),
            focus_handle: cx.focus_handle(),
            _content_events: content_events,
        }
    }

    /// Carries out what the content asks for.
    fn follow_content(
        &mut self,
        _: &Entity<PreviewContent>,
        event: &ContentEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ContentEvent::Body(change) => self.change_body(change, window, cx),
            ContentEvent::OpenUrl(url) => cx.open_url(url),
            ContentEvent::OpenFolder(path) => cx.emit(PreviewEvent::OpenFolder(path.clone())),
            ContentEvent::ScrollToHeading(anchor) => {
                if let Body::Rendered(view) = &self.body {
                    view.update(cx, |view, cx| view.scroll_to_heading(anchor, cx));
                }
            }
        }
    }

    /// Reads the diff again when the preview shows a change, because the changes list
    /// updated (`docs/design.md`, Sidebar).
    pub(crate) fn refresh_change(&mut self, cx: &mut Context<Self>) {
        self.content.update(cx, PreviewContent::refresh_change);
    }

    /// Follows a link in the Rendered Markdown (`docs/design.md`, Rendered Markdown).
    fn follow_link(
        &mut self,
        _: &Entity<MarkdownView>,
        event: &MarkdownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let MarkdownEvent::FollowLink(written) = event;
        self.content
            .update(cx, |content, cx| content.follow_link(written, cx));
    }

    /// The absolute path of the file.
    pub(crate) fn path<'a>(&self, cx: &'a App) -> &'a Path {
        &self.content.read(cx).header().path
    }

    /// Where the window shows the preview when it has room for the panel beside the grid.
    pub(crate) fn place(&self) -> Place {
        self.place
    }

    /// Takes `shown`, where the window shows the preview now, for the header's move button,
    /// and gives back where the window showed it before.
    pub(crate) fn set_shown_place(&mut self, shown: Place) -> Place {
        std::mem::replace(&mut self.shown_place, shown)
    }

    /// Moves the preview to `place`.
    pub(crate) fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.place = place;
        cx.notify();
    }

    /// What the sheet's width fits: the grid for a side-by-side diff, and the decoded size of
    /// an image. Only call it while GPUI lays out or paints, as `decoded_size` reads the decode.
    pub(crate) fn sheet_fit(&self, window: &mut Window, cx: &mut App) -> SheetFit {
        if self.diff_form(cx) == Some(DiffForm::SideBySide) {
            return SheetFit::Grid;
        }
        let Body::Image(path) = &self.body else {
            return SheetFit::Usual;
        };
        decoded_size(path, window, cx).map_or(SheetFit::Usual, SheetFit::Image)
    }

    /// What the preview shows, without the view around it.
    #[cfg(all(test, unix))]
    pub(crate) fn content<'a>(&self, cx: &'a App) -> &'a PreviewContent {
        self.content.read(cx)
    }

    /// Whether the Search row of the text is open, or `None` for a preview without text.
    fn search_state(&self) -> Option<Search> {
        self.text().map(|text| match text.search_row {
            Some(_) => Search::Open,
            None => Search::Closed,
        })
    }

    /// The search of the text preview, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn search(&self, cx: &App) -> Option<Search> {
        let search = self.search_state();
        assert!(
            search != Some(Search::Closed)
                || self
                    .editor()
                    .is_some_and(|editor| !editor.read(cx).search_session().is_active()),
            "the text highlights no matches while the Search row is closed"
        );
        search
    }

    /// The note that the open Search row draws, such as "1 of 3".
    #[cfg(all(test, unix))]
    pub(crate) fn search_note(&self) -> Option<String> {
        self.text()?.search_row.as_ref()?.note()
    }

    /// The text in the field of the open Search row.
    #[cfg(all(test, unix))]
    pub(crate) fn search_query(&self, cx: &App) -> Option<String> {
        Some(self.text()?.search_row.as_ref()?.query(cx))
    }

    /// The text selected in the editor, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn selected_text(&self, cx: &App) -> Option<String> {
        self.editor()
            .map(|editor| editor.read(cx).selected_text().to_string())
    }

    /// The focus handle that gives the preview the keyboard. The Kit view of a text or a diff
    /// takes it, so the arrow keys move in it.
    pub(crate) fn keyboard_handle(&self, cx: &App) -> FocusHandle {
        match &self.body {
            Body::Text(text) => text.editor.read(cx).focus_handle(cx),
            Body::Rendered(view) => view.read(cx).focus_handle(cx),
            Body::Diff(diff) => diff.read(cx).focus_handle(cx),
            Body::Loading | Body::Message(_) | Body::Image(_) => self.focus_handle.clone(),
        }
    }

    /// The focus handle of the text, which a click in it focuses.
    #[cfg(all(test, unix))]
    pub(crate) fn text_focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        self.editor().map(|editor| editor.read(cx).focus_handle(cx))
    }

    /// The text that the editor shows, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn source_text(&self, cx: &App) -> Option<String> {
        self.editor()
            .map(|editor| editor.read(cx).value().to_string())
    }

    /// How far the editor has scrolled down, in pixels, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn text_scroll_offset(&self, cx: &App) -> Option<f32> {
        self.editor()
            .map(|editor| -f32::from(editor.read(cx).scroll_offset().y))
    }

    /// Each line that the editor has laid out, counted from zero, with the rows it takes, or
    /// `None` for a preview without text. A line that doesn't fit the sheet wraps onto more rows.
    #[cfg(all(test, unix))]
    pub(crate) fn rows_of_laid_out_lines(&self, cx: &App) -> Option<Vec<(usize, usize)>> {
        let editor = self.editor()?.read(cx);
        let line_height = editor.line_height()?;
        let lines = editor.visible_row_range()?;
        Some(
            lines
                .filter_map(|line| {
                    let bounds = editor.row_bounds(line)?;
                    Some((line, (bounds.size.height / line_height).round() as usize))
                })
                .collect(),
        )
    }

    /// Where the text preview's gutter and its first line's text start, in the window's x, or
    /// `None` for a preview without text or before the editor is laid out.
    #[cfg(all(test, unix))]
    pub(crate) fn gutter_and_text_left(&self, cx: &App) -> Option<(f32, f32)> {
        let editor = self.editor()?.read(cx);
        let text = editor.range_to_bounds(&(0..0))?;
        Some((
            f32::from(editor.input_bounds().left()),
            f32::from(text.left()),
        ))
    }

    /// The text that the Rendered Markdown shows, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn rendered_text(&self, cx: &App) -> Option<String> {
        self.rendered().map(|view| view.read(cx).rendered_text(cx))
    }

    /// How far the Rendered Markdown has scrolled, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn markdown_scroll_position(&self, cx: &App) -> Option<ScrollPosition> {
        self.rendered()
            .map(|view| view.read(cx).scroll_position(cx))
    }

    /// The element that scrolls the text to its marked line, or `None` without a mark.
    fn mark_scroller(&self) -> Option<impl IntoElement + use<>> {
        let text = self.text()?;
        Some(text.mark.as_ref()?.scroller(&text.editor))
    }

    /// The element that draws the marked line's gray under the text, or `None` without a mark.
    fn mark_band(&self) -> Option<impl IntoElement + use<>> {
        let text = self.text()?;
        Some(text.mark.as_ref()?.band(&text.editor))
    }

    /// The line and the column that the preview marks, which "Open in editor" passes on, or
    /// `None` without a mark.
    pub(crate) fn marked_at(&self, cx: &App) -> Option<Position> {
        self.content.read(cx).marked_at()
    }

    /// The line that the preview marks, when its editor shows the mark. `None` without a mark,
    /// or while the row isn't laid out.
    #[cfg(all(test, unix))]
    pub(crate) fn marked_line(&self, cx: &App) -> Option<MarkedLine> {
        let text = self.text()?;
        text.mark.as_ref()?.shown_in(text.editor.read(cx))
    }

    /// The text that the body shows, or `None` for a preview without text.
    fn text(&self) -> Option<&TextBody> {
        match &self.body {
            Body::Text(text) => Some(text),
            Body::Loading
            | Body::Message(_)
            | Body::Image(_)
            | Body::Rendered(_)
            | Body::Diff(_) => None,
        }
    }

    /// The editor of the text, or `None` for a preview without text.
    fn editor(&self) -> Option<&Entity<EditorState>> {
        self.text().map(|text| &text.editor)
    }

    /// The Rendered Markdown, or `None` for a preview without it.
    fn rendered(&self) -> Option<&Entity<MarkdownView>> {
        match &self.body {
            Body::Rendered(view) => Some(view),
            Body::Loading | Body::Message(_) | Body::Image(_) | Body::Text(_) | Body::Diff(_) => {
                None
            }
        }
    }

    /// The diff, or `None` for a preview without one that Kit can read.
    fn diff(&self) -> Option<&Entity<DiffState>> {
        match &self.body {
            Body::Diff(diff) => Some(diff),
            Body::Loading
            | Body::Message(_)
            | Body::Image(_)
            | Body::Text(_)
            | Body::Rendered(_) => None,
        }
    }

    /// How the preview shows its diff, or `None` for a preview of another kind.
    pub(crate) fn diff_form(&self, cx: &App) -> Option<DiffForm> {
        self.diff().map(|diff| form_of(diff.read(cx).mode()))
    }

    /// What the switch in the footer switches, or `None` for a preview without one.
    fn switch(&self, cx: &App) -> Option<Switch> {
        self.content
            .read(cx)
            .markdown_form()
            .map(Switch::Markdown)
            .or_else(|| self.diff_form(cx).map(Switch::Diff))
    }

    /// The block at the top of the Rendered Markdown's page, or `None` for a preview without
    /// it.
    #[cfg(all(test, unix))]
    pub(crate) fn markdown_top_block(&self, cx: &App) -> Option<TopBlock> {
        self.rendered().map(|view| view.read(cx).top_block(cx))
    }

    fn toggle_markdown_source(
        &mut self,
        _: &ToggleMarkdownSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch_markdown(window, cx);
    }

    /// Finds in the text, as `preview::find` decides.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match preview::find(self.content.read(cx).markdown_form(), self.search_state()) {
            Find::Nothing => {}
            Find::OpenRow => self.open_search(window, cx),
            Find::OpenRowOnSource => {
                self.switch_markdown(window, cx);
                self.open_search(window, cx);
            }
            Find::SelectQuery => {
                if let Some(row) = self.text().and_then(|text| text.search_row.as_ref()) {
                    row.select_query(window, cx);
                }
            }
        }
    }

    /// Opens the Search row of the text with the keyboard in its field.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Body::Text(text) = &mut self.body else {
            return;
        };
        text.search_row = Some(SearchRow::open(
            SEARCH_PLACEHOLDER,
            Self::search_for,
            window,
            cx,
        ));
        cx.notify();
    }

    /// Kit's search key, which Kit's editor passes on because its own search panel is off.
    fn search_key(&mut self, _: &input::Search, window: &mut Window, cx: &mut Context<Self>) {
        self.find(window, cx);
    }

    /// Kit's replace key, which opens the Search row too, because the preview is read-only.
    fn replace_key(&mut self, _: &input::Replace, window: &mut Window, cx: &mut Context<Self>) {
        self.find(window, cx);
    }

    /// Finds `query` in the text. It ignores case unless it has a capital letter, as the Search
    /// row of a terminal does (`docs/design.md`, Sidebar).
    fn search_for(&mut self, query: &str, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else {
            return;
        };
        let ignores_case = !search::is_case_sensitive(query);
        editor.update(cx, |editor, cx| {
            editor.set_search_query(query, ignores_case, cx);
        });
        self.show_search_note(cx);
    }

    /// Goes to the next match on Enter and to the previous one on Shift+Enter, and stops at the
    /// last and the first match.
    fn step(&mut self, enter: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else {
            return;
        };
        let matcher = &editor.read(cx).search_session().matcher;
        let at_end = search::is_at_end(matcher.current_match_index(), matcher.len(), enter.shift);
        editor.update(cx, |editor, cx| {
            // Kit's moves go round at the ends, and only they scroll. At an end, a step back
            // and on again keeps the match current and scrolls it into view, as a terminal's
            // Search row does.
            if at_end {
                go_to_match(editor, !enter.shift, cx);
            }
            go_to_match(editor, enter.shift, cx);
        });
        self.show_search_note(cx);
    }

    /// Makes the Search row say what the search of the text found.
    fn show_search_note(&mut self, cx: &mut Context<Self>) {
        let Body::Text(TextBody {
            editor,
            search_row: Some(row),
            ..
        }) = &mut self.body
        else {
            return;
        };
        let session = editor.read(cx).search_session();
        let matcher = &session.matcher;
        let note = search::note(&session.query, matcher.current_match_index(), matcher.len());
        row.set_note(note);
        cx.notify();
    }

    /// Closes the Search row, which clears the highlights and gives the keyboard to the text.
    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Body::Text(text) = &mut self.body {
            text.search_row = None;
            text.editor.update(cx, EditorState::close_search);
        }
        self.keyboard_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Shows a Markdown file in the form it doesn't show now.
    fn switch_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let change = self
            .content
            .update(cx, |content, _| content.switch_markdown_form());
        self.change_body(&change, window, cx);
    }

    /// Shows a Markdown file in `form`.
    fn show_markdown(&mut self, form: MarkdownForm, window: &mut Window, cx: &mut Context<Self>) {
        let change = self
            .content
            .update(cx, |content, _| content.show_markdown_form(form));
        self.change_body(&change, window, cx);
    }

    /// Shows the form of the segment that took a click, as `Switch::to` decides from the form
    /// shown when the click comes.
    fn show_segment(&mut self, clicked: Switch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.switch(cx).and_then(|shown| shown.to(clicked)) else {
            return;
        };
        match form {
            Switch::Markdown(form) => self.show_markdown(form, window, cx),
            Switch::Diff(form) => self.show_diff(form, cx),
        }
    }

    fn toggle_side_by_side_diff(
        &mut self,
        _: &ToggleSideBySideDiff,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch_diff(cx);
    }

    /// Shows the diff in the form it doesn't show now, and makes that the form every diff opens
    /// in (`docs/design.md`, Look).
    fn switch_diff(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.diff_form(cx) else {
            return;
        };
        self.show_diff(form.switched(), cx);
    }

    /// Shows the diff in `form`, and makes that the form every diff opens in.
    fn show_diff(&mut self, form: DiffForm, cx: &mut Context<Self>) {
        let Some(diff) = self.diff() else {
            return;
        };
        diff.update(cx, |diff, cx| diff.set_mode(mode_of(form), cx));
        settings::set_diff_form(form, cx);
        cx.notify();
    }

    /// Closes what `preview::close` says: the Search row or the preview.
    fn close(&mut self, _: &ClosePreview, window: &mut Window, cx: &mut Context<Self>) {
        match preview::close(self.search_state()) {
            Close::SearchRow => self.close_search(window, cx),
            Close::Preview => cx.emit(PreviewEvent::Close),
        }
    }

    /// Does to the body what the content decided.
    fn change_body(&mut self, change: &BodyChange, window: &mut Window, cx: &mut Context<Self>) {
        match change {
            BodyChange::Nothing => {}
            BodyChange::Text => self.take_new_text(window, cx),
            BodyChange::View => self.replace_body(window, cx),
            BodyChange::Image(path) => {
                forget_image(path, window, cx);
                self.replace_body(window, cx);
            }
        }
    }

    /// Gives the editor the content's text. The editor keeps its scroll.
    fn take_new_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = self.content.read(cx);
        let at = content.marked_at();
        let (Body::Text(TextBody { editor, mark, .. }), Some(text)) =
            (&self.body, content.source_text())
        else {
            return;
        };
        let text = SharedString::new(text);
        editor.update(cx, |editor, cx| {
            let scroll = editor.scroll_offset();
            editor.set_value(text.clone(), window, cx);
            // The mark stays on its line number and doesn't follow the text
            // (`docs/design.md`, Look).
            if let (Some(mark), Some(at)) = (mark, at) {
                mark.place_cursor(at, editor, &text, cx);
            }
            editor.set_scroll_offset(scroll, cx);
        });
        self.show_search_note(cx);
        cx.notify();
    }

    /// Makes the body from what the content has now, and moves the keyboard into it when the
    /// preview had the keyboard. The Search row searched the text that goes, so it closes.
    fn replace_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let top = self.rendered().map(|view| view.read(cx).scroll_top(cx));
        let body = self
            .content
            .update(cx, |content, cx| Body::of(content, top, window, cx));
        if let Body::Rendered(view) = &body {
            // The subscription ends with the view, when the preview shows something else.
            cx.subscribe_in(view, window, Self::follow_link).detach();
        }
        let had_keyboard = self.focus_handle.contains_focused(window, cx);
        self.body = body;
        if had_keyboard {
            self.keyboard_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn render_body(&self, cx: &App) -> AnyElement {
        let dim = look::hsla(look::theme(cx).dim);
        let size = look::label_size(cx);
        match &self.body {
            Body::Loading => message("Loading…", dim, size),
            Body::Message(text) => message(text.clone(), dim, size),
            Body::Image(path) => img(path.clone())
                .object_fit(ObjectFit::ScaleDown)
                .with_fallback(move || message("This image can't be shown.", dim, size))
                // Inset on every side, because GPUI keeps the image's own aspect ratio for
                // the element, and a square image in a full-size element grew past the
                // bottom of the preview.
                .absolute()
                .inset_0()
                .size_full()
                .into_any_element(),
            Body::Text(text) => div()
                // Kit pads its editor by its own numbers, so the editor reaches past the body by
                // them, and the numbers start and the text wraps at the body's edges
                // (`docs/design.md`, Look).
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-KIT_EDITOR_GUTTER_PADDING))
                .right(px(-KIT_EDITOR_PADDING_X))
                .child(
                    Editor::new(&text.editor)
                        .readonly(true)
                        // A text file sits straight on the sheet, with no box of Kit's around
                        // it (`docs/design.md`, Sidebar).
                        .appearance(false)
                        // The numbers stand as far from the text as in the search in files.
                        .gutter_style(GutterStyle::default().with_gap(px(ROW_GAP)))
                        .size_full(),
                )
                .into_any_element(),
            Body::Rendered(view) => view.clone().into_any_element(),
            Body::Diff(diff) => Diff::new(diff)
                // Kit's frame has the sheet's color, so it would show nothing and only take room
                // from the diff.
                .border_0()
                // The sheet's header names the file already (`docs/design.md`, Look).
                .header_visible(false)
                .size_full()
                .into_any_element(),
        }
    }
}

impl Body {
    /// The body of what `content` has now. Rendered Markdown starts at the scroll `top` of the
    /// Rendered Markdown that it follows.
    fn of(
        content: &PreviewContent,
        top: Option<ListOffset>,
        window: &mut Window,
        cx: &mut App,
    ) -> Body {
        let at = content.marked_at();
        let Some(preview) = content.preview() else {
            return Body::Loading;
        };
        match preview {
            Preview::Message(text) => Body::Message(text.into()),
            Preview::Image(path) => Body::Image(path.as_path().into()),
            Preview::Text { text, language } => {
                Body::Text(TextBody::new(text, language, at, window, cx))
            }
            Preview::Markdown { text, images } => match content.form() {
                MarkdownForm::Rendered => Body::Rendered(cx.new(|cx| {
                    let mut view = MarkdownView::new(text, images, cx);
                    if let Some(top) = top {
                        view.keep_scroll(top, cx);
                    }
                    view
                })),
                MarkdownForm::Source => {
                    Body::Text(TextBody::new(text, MARKDOWN_LANGUAGE, at, window, cx))
                }
            },
            Preview::Diff(patch) => match DiffFile::parse(patch) {
                Ok(files) => {
                    let mode = mode_of(settings::diff_form(cx));
                    Body::Diff(cx.new(|cx| DiffState::new(files, cx).with_mode(mode)))
                }
                // Kit can't read some patches, such as the combined diff of a conflict, so
                // they show as text.
                Err(_) => Body::Text(TextBody::new(patch, "diff", None, window, cx)),
            },
        }
    }
}

impl TextBody {
    /// The body of `text`, highlighted as `language`, with the line of `at` marked.
    fn new(
        text: &str,
        language: &str,
        at: Option<Position>,
        window: &mut Window,
        cx: &mut App,
    ) -> TextBody {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                // The preview's Search row drives Kit's search in place of Kit's own panel
                // (`docs/design.md`, Sidebar).
                .searchable(false)
                .language(language.to_string())
                // Kit draws the guides in its border color, the sheet's, so they would show
                // nowhere but as stripes across the marked line's gray.
                .indent_guides(false)
                // The fold column would stand between the sheet's padding and the line
                // numbers, and the preview is read-only.
                .folding(false)
                .default_value(text.to_string())
        });
        let mark = at.map(|at| editor.update(cx, |editor, cx| Mark::new(at, editor, text, cx)));
        TextBody {
            editor,
            mark,
            search_row: None,
        }
    }
}

/// A message of the preview, such as "The file was deleted.", in dim text at a label's `size`
/// in the middle of the body (`docs/design.md`, Look).
fn message(text: impl Into<SharedString>, dim: Hsla, size: f32) -> AnyElement {
    div()
        .font_family(look::SYSTEM_FONT)
        .text_size(px(size))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(dim)
        .child(text.into())
        .into_any_element()
}

/// The size that `img` draws the image file at `path` at, from GPUI's decode of the file,
/// which `img` draws from too. `None` until the decode finishes, and then GPUI draws the view
/// that asked again. Only call it while GPUI lays out or paints.
fn decoded_size(path: &Arc<Path>, window: &mut Window, cx: &mut App) -> Option<ImageSize> {
    let resource = Resource::Path(path.clone());
    // A file that GPUI can't decode shows "This image can't be shown." on the usual sheet, so
    // the reason doesn't matter here.
    let decode = window.use_asset::<ImgResourceLoader>(&resource, cx)?.ok()?;
    let pixels = decode.size(0);
    Some(ImageSize::drawn(
        path,
        pixels.width.0 as u32,
        pixels.height.0 as u32,
        SMOOTH_SVG_SCALE_FACTOR,
    ))
}

/// Makes the next match of the editor's search current, or with `backward` the previous one,
/// and scrolls the text so it shows.
fn go_to_match(editor: &mut EditorState, backward: bool, cx: &mut Context<EditorState>) {
    if backward {
        editor.previous_search_match(cx);
    } else {
        editor.next_search_match(cx);
    }
}

/// Kit's mode for a diff that shows in `form`.
fn mode_of(form: DiffForm) -> DiffMode {
    match form {
        DiffForm::Unified => DiffMode::Unified,
        DiffForm::SideBySide => DiffMode::Split,
    }
}

/// The form of a diff that Kit shows in `mode`.
fn form_of(mode: DiffMode) -> DiffForm {
    // Kit marks `DiffMode` non-exhaustive, so a `match` would need an arm for modes to come.
    if mode == DiffMode::Split {
        DiffForm::SideBySide
    } else {
        DiffForm::Unified
    }
}

/// Drops GPUI's decode of the image file at `path`, which GPUI keeps by the path, so `img`
/// and `decoded_size` read the file again.
fn forget_image(path: &Path, window: &mut Window, cx: &mut App) {
    let resource = Resource::Path(path.into());
    // The decode's texture stays in the window's atlas until it is dropped. A decode that
    // failed or is still running has no texture.
    if let Some(Ok(image)) = cx.fetch_asset::<ImgResourceLoader>(&resource) {
        cx.drop_image(image, Some(window));
    }
    cx.remove_asset::<ImgResourceLoader>(&resource);
}

/// `button` of the preview, which a click on runs `command`. Its debug selector names it by
/// `name`. A button that shows only its icon has a tooltip with the command's label and `key`.
fn button(
    shown: &Button,
    command: Command,
    name: &'static str,
    key: Option<&KeyLabel>,
    this: &Entity<PreviewView>,
    cx: &App,
) -> impl IntoElement + use<> {
    // The preview closes through its own entity, so the close button works whichever element
    // has the keyboard. A click in the sidebar gives it the keyboard with the preview open, and
    // an action dispatched from there misses the preview.
    let this = this.clone();
    let tooltip_key = shown.label.is_none().then(|| key.cloned());
    shown
        .render(cx)
        .id(name)
        .debug_selector(move || format!("preview-{name}"))
        .when_some(tooltip_key, |button, key| {
            button.tooltip(move |window, cx| {
                let text = match &key {
                    Some(key) => format!("{}  {}", command.label(), key.as_str()).into(),
                    None => command.label().into(),
                };
                kit::tooltip(text, window, cx)
            })
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            let event = if command == Command::ClosePreview {
                PreviewEvent::Close
            } else {
                PreviewEvent::Run(command)
            };
            this.update(cx, |_, cx| cx.emit(event));
            cx.stop_propagation();
        })
}

/// A press on the header or the footer keeps the selection, so it leaves the keyboard where it
/// is, and the copy key still reaches the text that shows selected. From an open field the
/// window takes the keyboard, so the field writes or cancels.
fn keep_keyboard(_: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    if !crate::window::field_has_keyboard(window, cx) {
        window.prevent_default();
    }
}

/// "Copy path" and "Open in editor" in the form `fit` of the footer, with `keys` when the
/// form shows them.
fn footer_buttons(fit: FooterFit, keys: &[Option<KeyLabel>; 2]) -> [Button<'_>; 2] {
    let key = |index: usize| keys[index].as_ref().filter(|_| fit.shows_keys());
    let copy_path = if fit.copy_path_shows_label() {
        Button::new(ButtonWeight::Gray, Command::CopyPath.label()).with_icon(Icon::Copy)
    } else {
        Button::icon_only(ButtonWeight::Gray, Icon::Copy)
    };
    [
        copy_path.with_key(key(0)),
        Button::new(ButtonWeight::Filled, Command::OpenInEditor.label()).with_key(key(1)),
    ]
}

impl Focusable for PreviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl PreviewView {
    /// The header: the file's icon, name and folder from the left, and the button that moves
    /// the preview and the close button without a fill at the right, the close icon ending one
    /// padding from the edge (`docs/design.md`, Look).
    fn render_header(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dim = look::hsla(look::theme(cx).dim);
        let header = self.content.read(cx).header();
        let (name, folder) = (header.name.clone(), header.folder.clone());
        let close_key = self.shown_key(Command::ClosePreview, window);
        let close = Button::icon_only(ButtonWeight::Plain, Icon::Close);
        let (move_command, move_icon) = match self.shown_place.moved() {
            Place::Beside => (Command::ShowPreviewBeside, Icon::Beside),
            Place::Over => (Command::ShowPreviewOver, Icon::Over),
        };
        let move_key = self.shown_key(move_command, window);
        let move_button = Button::icon_only(ButtonWeight::Plain, move_icon);
        div()
            .debug_selector(|| "preview-header".into())
            // A press on a button here moves or switches the body under the held pointer, and
            // Kit's selection layer would select the text that comes to lie under it.
            .keep_text_selection("preview-header")
            .on_any_mouse_down(keep_keyboard)
            .flex_none()
            .h(px(look::bar_height(cx)))
            .pl(px(PADDING))
            .pr(px(look::plain_button_inset(cx)))
            .flex()
            .items_center()
            .gap(px(BAR_GAP))
            .child(look::parts::icon(Icon::File, dim, cx).debug_selector(|| "preview-icon".into()))
            .child(
                // A long folder gives way first, and the close button never does.
                div()
                    .debug_selector(|| "preview-title".into())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(BAR_GAP))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .debug_selector(|| "preview-name".into())
                            .flex_none()
                            .font_weight(FILE_NAME_WEIGHT)
                            .child(name),
                    )
                    .child(
                        // The end of a path names the folder, so the start gives way, as in
                        // the toolbar.
                        div()
                            .debug_selector(|| "preview-folder".into())
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .text_color(dim)
                            .child(folder),
                    ),
            )
            .child(button(
                &move_button,
                move_command,
                "Move",
                move_key.as_ref(),
                &cx.entity(),
                cx,
            ))
            .child(button(
                &close,
                Command::ClosePreview,
                "Close",
                close_key.as_ref(),
                &cx.entity(),
                cx,
            ))
    }

    /// The footer: the switch of segments 8 from the left edge, and "Copy path" and "Open in
    /// editor" ending 8 from the right edge, in the widest form that fits (`docs/design.md`,
    /// Look).
    fn render_footer(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let keys = [Command::CopyPath, Command::OpenInEditor]
            .map(|command| self.shown_key(command, window));
        let switch = self.switch(cx).map(|switch| {
            let segments = switch.segments().map(|shown| {
                let this = this.clone();
                controls::segment(shown.label, shown.current, cx)
                    .debug_selector(move || format!("preview-{}", shown.label))
                    // The segments switch through the preview's own entity, as the close
                    // button closes it, so they work while the sidebar has the keyboard.
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        this.update(cx, |this, cx| this.show_segment(shown.form, window, cx));
                    })
            });
            controls::segments(SegmentsHeight::Control, segments, cx)
                .debug_selector(|| "preview-switch".into())
        });
        div()
            .debug_selector(|| "preview-footer".into())
            .keep_text_selection("preview-footer")
            .on_any_mouse_down(keep_keyboard)
            .flex_none()
            .h(px(look::bar_height(cx)))
            .px(px(BOX_SPACING))
            .flex()
            .items_center()
            .gap(px(BAR_GAP))
            .children(switch)
            .child(
                container_query(move |room, window, cx| {
                    let width = |fit| {
                        let buttons = footer_buttons(fit, &keys);
                        buttons
                            .iter()
                            .map(|shown| shown.width(window, cx))
                            .sum::<f32>()
                            + BAR_GAP * (buttons.len() - 1) as f32
                    };
                    let fit = preview::footer_fit(f32::from(room.width), width);
                    let [copy_path, open_in_editor] = footer_buttons(fit, &keys);
                    // Narrower than the narrowest form, the buttons are cut at the switch, so
                    // they never cover it or take its clicks.
                    div()
                        .size_full()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(BAR_GAP))
                        .child(button(
                            &copy_path,
                            Command::CopyPath,
                            "Copy path",
                            keys[0].as_ref(),
                            &this,
                            cx,
                        ))
                        .child(button(
                            &open_in_editor,
                            Command::OpenInEditor,
                            "Open in editor",
                            keys[1].as_ref(),
                            &this,
                            cx,
                        ))
                })
                .flex_1()
                .min_w_0(),
            )
    }

    /// The key that runs `command` in the preview, as its button or tooltip shows it.
    fn shown_key(&self, command: Command, window: &Window) -> Option<KeyLabel> {
        actions::shown_key(
            actions::action(command).as_ref(),
            &self.focus_handle,
            window,
        )
    }
}

impl Render for PreviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Kit reads its font size from its own theme, so the preview hands it the size every
        // time, as a change to the font size or the config file may come while it is open.
        kit::follow_look(cx);
        div()
            .key_context(SIDEBAR_CONTEXT)
            .child(
                // The window draws the sheet's background, corner and shadows around this view.
                div()
                    .key_context(PREVIEW_CONTEXT)
                    .track_focus(&self.focus_handle)
                    .on_action(cx.listener(Self::close))
                    .on_action(cx.listener(Self::toggle_markdown_source))
                    .on_action(cx.listener(Self::toggle_side_by_side_diff))
                    .on_action(cx.listener(Self::search_key))
                    .on_action(cx.listener(Self::replace_key))
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    // The mouse selects text in Kit's text view only under a selection layer,
                    // and only Rendered Markdown needs one. The layer makes the window's
                    // selection state in its prepaint, and the header registers its keep region
                    // only where that state exists, so the layer comes first.
                    .when(self.rendered().is_some(), |preview| {
                        preview.child(TextSelectionLayer)
                    })
                    .child(self.render_header(window, cx))
                    .children(
                        self.text()
                            .and_then(|text| text.search_row.as_ref())
                            .map(|row| {
                                // The field starts where the body's text starts, and "close" ends
                                // where the close icon above it ends (`docs/design.md`, Look).
                                row.render(Self::step, Self::close_search, window, cx)
                                    .px(px(PADDING))
                            }),
                    )
                    // Absolute, so an image's own size can't stretch the preview. The header
                    // and the footer hold the body's space at its top and bottom.
                    .child(
                        div()
                            .debug_selector(|| "preview-body".into())
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .mx(px(PADDING))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .children(self.mark_scroller())
                                    .children(self.mark_band())
                                    .child(self.render_body(cx)),
                            ),
                    )
                    .child(self.render_footer(window, cx)),
            )
            .size_full()
    }
}
