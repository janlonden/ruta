//! The preview on its sheet over the grid: a file's text with highlighting, Rendered Markdown,
//! an image, or a change's unified diff. This module is in the shell. GPUI Kit draws the
//! read-only editor and the diff, `markdown_view` draws Rendered Markdown, and GPUI's `img`
//! draws images. The Search row of a text drives the search of Kit's editor.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    ImgResourceLoader, IntoElement, MouseButton, ObjectFit, Render, Resource,
    SMOOTH_SVG_SCALE_FACTOR, SharedString, Window, container_query, div, img, prelude::*, px,
};
use gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffState};
use gpui_kit::component::input::{self, Editor, EditorState, Enter, GutterStyle};

use crate::actions::{
    self, ClosePreview, PREVIEW_CONTEXT, SIDEBAR_CONTEXT, ToggleMarkdownSource,
    ToggleSideBySideDiff,
};
use crate::colors::Theme;
use crate::command::Command;
use crate::config::KeyLabel;
use crate::kit;
use crate::look::{
    self, CORNER_PILL_INSET, FILE_NAME_WEIGHT, KIT_EDITOR_GUTTER_PADDING, KIT_EDITOR_PADDING_X,
    NAME_FOLDER_GAP, PADDING, PILL_GAP, PREVIEW_BAR_HEIGHT, ROW_GAP,
};
use crate::markdown::link::{self, Link};
use crate::markdown_view::{MarkdownEvent, MarkdownView};
#[cfg(all(test, unix))]
use crate::markdown_view::{ScrollPosition, TopBlock};
use crate::position::Position;
use crate::preview::{
    self, DiffForm, ImageSize, Load, MarkdownForm, Preview, SheetFit, Switch, TitleRow,
};
use crate::search;
use crate::search_row::SearchRow;
use crate::settings;
use crate::sidebar::Target;
use crate::watch;

mod mark;

use mark::Mark;
#[cfg(all(test, unix))]
pub(crate) use mark::MarkedLine;

/// What the field of the preview's Search row shows while it is empty.
const SEARCH_PLACEHOLDER: &str = "Find in the file";

/// How long the preview waits after its file changes before it reads the file again, because
/// an editor or an agent may write it in several steps.
const SETTLE: Duration = Duration::from_millis(100);

/// What the preview asks of the window.
pub(crate) enum PreviewEvent {
    Close,
    /// A link in Rendered Markdown leads to this folder, which opens in the file manager
    /// (`docs/design.md`, Rendered Markdown).
    OpenFolder(PathBuf),
}

/// The preview over the grid.
pub(crate) struct PreviewView {
    /// The root of the file tree, which the title row shows the path from.
    root: PathBuf,
    /// The file or the change that the preview shows.
    target: Target,
    title_row: TitleRow,
    /// `None` while the file or the diff loads.
    preview: Option<Preview>,
    shown: Option<Shown>,
    focus_handle: FocusHandle,
    loading: gpui::Task<()>,
    /// The link being followed, while the file system says what is at its path.
    following: gpui::Task<()>,
    /// The watch of the file, which ends when the preview closes or shows another file.
    watching: gpui::Task<()>,
    /// The line that a link named, which the preview marks until it closes.
    mark: Option<Mark>,
    /// The form that a Markdown file shows in. It lasts while the file is in the preview, also
    /// while the preview says that the file was deleted (`docs/design.md`, Rendered Markdown).
    form: MarkdownForm,
    /// The Search row of the text, while it is open.
    search_row: Option<SearchRow>,
}

/// The state of the search in the text preview, as a test reads it.
#[cfg(all(test, unix))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Search {
    /// The Search row is closed.
    Closed,
    /// The Search row is open, and the text highlights its matches.
    Open,
}

/// The name of Markdown in Kit's highlighter, for `.md` and `.markdown` files alike.
const MARKDOWN_LANGUAGE: &str = "markdown";

/// The Kit view that shows the preview, when it needs one.
enum Shown {
    Text(Entity<EditorState>),
    Markdown(Entity<MarkdownView>),
    /// The source of a Markdown file, as the text preview shows it.
    MarkdownSource(Entity<EditorState>),
    Diff(Entity<DiffState>),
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
        let mut view = PreviewView {
            root: root.to_path_buf(),
            title_row: TitleRow::of(&target, root),
            target,
            preview: None,
            shown: None,
            focus_handle: cx.focus_handle(),
            loading: gpui::Task::ready(()),
            following: gpui::Task::ready(()),
            watching: gpui::Task::ready(()),
            mark: at.map(Mark::new),
            form: MarkdownForm::opening(at),
            search_row: None,
        };
        view.load(Load::Open, window, cx);
        view.watch(window, cx);
        view
    }

    /// Shows `target` in place of what the preview shows, once it loads in the background.
    fn open(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.title_row = TitleRow::of(&target, &self.root);
        self.target = target;
        self.mark = None;
        self.form = MarkdownForm::opening(None);
        self.preview = None;
        self.replace_shown(None, window, cx);
        self.load(Load::Open, window, cx);
        self.watch(window, cx);
    }

    /// Reads the target off the main thread and shows it. A reload replaces what the preview
    /// shows in place.
    fn load(&mut self, load: Load, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.target.clone();
        let root = self.root.clone();
        self.loading = cx.spawn_in(window, async move |this, cx| {
            let preview = cx
                .background_spawn(async move { preview::load(&target, &root, load) })
                .await;
            // The update fails only once the preview is closed, and then nothing shows it.
            this.update_in(cx, |this, window, cx| match load {
                Load::Open => this.show(preview, window, cx),
                Load::Reload => this.reshow(preview, window, cx),
            })
            .ok();
        });
    }

    /// Watches the file that the preview shows, and reloads it when it changes on disk
    /// (`docs/design.md`, Sidebar). A diff reloads when the changes list updates instead.
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Target::File(path) = &self.target else {
            self.watching = gpui::Task::ready(());
            return;
        };
        let path = path.clone();
        self.watching = cx.spawn_in(window, async move |this, cx| {
            let (watcher, mut events) = cx
                .background_spawn({
                    let path = path.clone();
                    async move { watch::file_folder(&path) }
                })
                .await;
            // Without a watch the preview keeps what it shows (`docs/design.md`, Sidebar).
            let Ok(_watcher) = watcher else {
                return;
            };
            while watch::next_change(
                &mut events,
                |event| watch::is_about(event, &path),
                || cx.background_executor().timer(SETTLE),
            )
            .await
            {
                let reloads =
                    this.update_in(cx, |this, window, cx| this.load(Load::Reload, window, cx));
                if reloads.is_err() {
                    break;
                }
            }
        });
    }

    /// Reads the diff again when the preview shows a change, because the changes list
    /// updated (`docs/design.md`, Sidebar).
    pub(crate) fn refresh_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.target {
            Target::Change(_) => self.load(Load::Reload, window, cx),
            Target::File(_) => {}
        }
    }

    /// Follows a link in the Rendered Markdown of `view` (`docs/design.md`, Rendered
    /// Markdown). Whether the path is a file or a folder is read in the background.
    fn follow_link(
        &mut self,
        view: &Entity<MarkdownView>,
        event: &MarkdownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let MarkdownEvent::FollowLink(written) = event;
        let written = written.clone();
        let file = self.path().to_path_buf();
        let view = view.clone();
        self.following = cx.spawn_in(window, async move |this, cx| {
            let link = cx
                .background_spawn(async move { link::resolve(&written, &file, preview::found) })
                .await;
            // The update fails only once the preview is closed, and then nothing follows it.
            this.update_in(cx, |this, window, cx| match link {
                Link::Web(url) | Link::Other(url) => cx.open_url(&url),
                Link::File(path) | Link::Missing(path) => {
                    this.open(Target::File(path), window, cx);
                }
                Link::Folder(path) => cx.emit(PreviewEvent::OpenFolder(path)),
                Link::Anchor(anchor) => {
                    view.update(cx, |view, cx| view.scroll_to_heading(&anchor, cx));
                }
            })
            .ok();
        });
    }

    /// The absolute path of the file.
    pub(crate) fn path(&self) -> &Path {
        &self.title_row.path
    }

    /// The path of the image that the preview shows, or `None` while the file loads and for a
    /// preview without an image.
    fn image_path(&self) -> Option<&Path> {
        self.preview.as_ref()?.image_path()
    }

    /// What the sheet's width fits: the grid for a side-by-side diff, and the decoded size of
    /// an image. Only call it while GPUI lays out or paints, as `decoded_size` reads the decode.
    pub(crate) fn sheet_fit(&self, window: &mut Window, cx: &mut App) -> SheetFit {
        if self.diff_form(cx) == Some(DiffForm::SideBySide) {
            return SheetFit::Grid;
        }
        self.image_path()
            .map(Arc::<Path>::from)
            .and_then(|path| decoded_size(&path, window, cx))
            .map_or(SheetFit::Usual, SheetFit::Image)
    }

    /// What the preview shows, once it has loaded.
    #[cfg(all(test, unix))]
    pub(crate) fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    /// The search of the text preview, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn search(&self, cx: &App) -> Option<Search> {
        self.text().map(|editor| {
            if self.search_row.is_some() {
                return Search::Open;
            }
            assert!(
                !editor.read(cx).search_session().is_active(),
                "the text highlights no matches while the Search row is closed"
            );
            Search::Closed
        })
    }

    /// The note that the open Search row draws, such as "1 of 3".
    #[cfg(all(test, unix))]
    pub(crate) fn search_note(&self) -> Option<String> {
        self.search_row.as_ref()?.note()
    }

    /// The text in the field of the open Search row.
    #[cfg(all(test, unix))]
    pub(crate) fn search_query(&self, cx: &App) -> Option<String> {
        Some(self.search_row.as_ref()?.query(cx))
    }

    /// The text selected in the editor, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn selected_text(&self, cx: &App) -> Option<String> {
        self.text()
            .map(|editor| editor.read(cx).selected_text().to_string())
    }

    /// The focus handle that gives the preview the keyboard. The Kit view of a text or a diff
    /// takes it, so the arrow keys move in it.
    pub(crate) fn keyboard_handle(&self, cx: &App) -> FocusHandle {
        match &self.shown {
            Some(Shown::Text(editor) | Shown::MarkdownSource(editor)) => {
                editor.read(cx).focus_handle(cx)
            }
            Some(Shown::Markdown(view)) => view.read(cx).focus_handle(cx),
            Some(Shown::Diff(diff)) => diff.read(cx).focus_handle(cx),
            None => self.focus_handle.clone(),
        }
    }

    /// The focus handle of the text, which a click in it focuses.
    #[cfg(all(test, unix))]
    pub(crate) fn text_focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        self.text().map(|editor| editor.read(cx).focus_handle(cx))
    }

    /// The text that the editor shows, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn source_text(&self, cx: &App) -> Option<String> {
        self.text()
            .map(|editor| editor.read(cx).value().to_string())
    }

    /// How far the editor has scrolled down, in pixels, or `None` for a preview without text.
    #[cfg(all(test, unix))]
    pub(crate) fn text_scroll_offset(&self, cx: &App) -> Option<f32> {
        self.text()
            .map(|editor| -f32::from(editor.read(cx).scroll_offset().y))
    }

    /// Each line that the editor has laid out, counted from zero, with the rows it takes, or
    /// `None` for a preview without text. A line that doesn't fit the sheet wraps onto more rows.
    #[cfg(all(test, unix))]
    pub(crate) fn rows_of_laid_out_lines(&self, cx: &App) -> Option<Vec<(usize, usize)>> {
        let editor = self.text()?.read(cx);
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
        let editor = self.text()?.read(cx);
        let text = editor.range_to_bounds(&(0..0))?;
        Some((
            f32::from(editor.input_bounds().left()),
            f32::from(text.left()),
        ))
    }

    /// The text that the Rendered Markdown shows, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn rendered_text(&self, cx: &App) -> Option<String> {
        self.markdown().map(|view| view.read(cx).rendered_text(cx))
    }

    /// How far the Rendered Markdown has scrolled, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    pub(crate) fn markdown_scroll_position(&self, cx: &App) -> Option<ScrollPosition> {
        self.markdown()
            .map(|view| view.read(cx).scroll_position(cx))
    }

    /// The element that scrolls the text to its marked line, or `None` without a mark or a text.
    fn mark_scroller(&self) -> Option<impl IntoElement + use<>> {
        Some(self.mark.as_ref()?.scroller(self.text()?))
    }

    /// The element that draws the marked line's gray under the text, or `None` without a mark
    /// or a text.
    fn mark_band(&self) -> Option<impl IntoElement + use<>> {
        Some(self.mark.as_ref()?.band(self.text()?))
    }

    /// The line and the column that the preview marks, which "Open in editor" passes on, or
    /// `None` without a mark.
    pub(crate) fn marked_at(&self) -> Option<Position> {
        self.mark.as_ref().map(Mark::at)
    }

    /// The line that the preview marks, when its editor shows the mark. `None` without a mark,
    /// or while the row isn't laid out.
    #[cfg(all(test, unix))]
    pub(crate) fn marked_line(&self, cx: &App) -> Option<MarkedLine> {
        self.mark.as_ref()?.shown_in(self.text()?.read(cx))
    }

    /// The editor of the text preview or of a Markdown file's source, or `None` for a preview
    /// without text.
    fn text(&self) -> Option<&Entity<EditorState>> {
        match &self.shown {
            Some(Shown::Text(editor) | Shown::MarkdownSource(editor)) => Some(editor),
            Some(Shown::Markdown(_) | Shown::Diff(_)) | None => None,
        }
    }

    /// The Rendered Markdown, or `None` for a preview without it.
    #[cfg(all(test, unix))]
    fn markdown(&self) -> Option<&Entity<MarkdownView>> {
        match &self.shown {
            Some(Shown::Markdown(view)) => Some(view),
            Some(Shown::Text(_) | Shown::MarkdownSource(_) | Shown::Diff(_)) | None => None,
        }
    }

    /// How the preview shows its Markdown file, or `None` for a preview of another kind.
    fn markdown_form(&self) -> Option<MarkdownForm> {
        match &self.shown {
            Some(Shown::Markdown(_) | Shown::MarkdownSource(_)) => Some(self.form),
            Some(Shown::Text(_) | Shown::Diff(_)) | None => None,
        }
    }

    /// How the preview shows its diff, or `None` for a preview of another kind.
    pub(crate) fn diff_form(&self, cx: &App) -> Option<DiffForm> {
        match &self.shown {
            Some(Shown::Diff(diff)) => Some(form_of(diff.read(cx).mode())),
            Some(Shown::Text(_) | Shown::Markdown(_) | Shown::MarkdownSource(_)) | None => None,
        }
    }

    /// What the switch in the row of actions switches, or `None` for a preview without one.
    fn switch(&self, cx: &App) -> Option<Switch> {
        self.markdown_form()
            .map(Switch::Markdown)
            .or_else(|| self.diff_form(cx).map(Switch::Diff))
    }

    /// The block at the top of the Rendered Markdown's page, or `None` for a preview without
    /// it.
    #[cfg(all(test, unix))]
    pub(crate) fn markdown_top_block(&self, cx: &App) -> Option<TopBlock> {
        self.markdown().map(|view| view.read(cx).top_block(cx))
    }

    fn toggle_markdown_source(
        &mut self,
        _: &ToggleMarkdownSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch_markdown(window, cx);
    }

    /// Opens the Search row of the text with the keyboard in its field, and first shows
    /// Rendered Markdown as source (`docs/design.md`, Rendered Markdown). On an open row it
    /// selects the query, so typing replaces it. A diff and an image have no search.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.markdown_form() == Some(MarkdownForm::Rendered) {
            self.switch_markdown(window, cx);
        }
        if self.text().is_none() {
            return;
        }
        if let Some(row) = &self.search_row {
            row.select_query(window, cx);
            return;
        }
        self.search_row = Some(SearchRow::open(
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
        let Some(editor) = self.text().cloned() else {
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
        let Some(editor) = self.text().cloned() else {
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
        let (true, Some(editor)) = (self.search_row.is_some(), self.text()) else {
            return;
        };
        let session = editor.read(cx).search_session();
        let matcher = &session.matcher;
        let note = search::note(&session.query, matcher.current_match_index(), matcher.len());
        let Some(row) = &mut self.search_row else {
            return;
        };
        row.set_note(note);
        cx.notify();
    }

    /// Closes the Search row, which clears the highlights and gives the keyboard to the text.
    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_row = None;
        if let Some(editor) = self.text().cloned() {
            editor.update(cx, EditorState::close_search);
        }
        self.keyboard_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Shows a Markdown file in the form it doesn't show now. The switch lasts while the file is
    /// in the preview, because every file that the preview opens shows rendered
    /// (`docs/design.md`, Rendered Markdown).
    fn switch_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(form), Some(preview)) = (self.markdown_form(), self.preview.as_ref()) else {
            return;
        };
        self.form = form.switched();
        let shown = Self::view_of(preview, self.form, self.mark.as_ref(), window, cx);
        self.replace_shown(shown, window, cx);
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
        let Some(Shown::Diff(diff)) = &self.shown else {
            return;
        };
        let form = form_of(diff.read(cx).mode()).switched();
        diff.update(cx, |diff, cx| diff.set_mode(mode_of(form), cx));
        settings::set_diff_form(form, cx);
        cx.notify();
    }

    /// Closes the Search row when it is open, and the preview otherwise. The row's field closes
    /// the row on Esc itself, but the text passes Esc on, so with the keyboard in the text the
    /// preview's Esc must close the row first (`docs/design.md`, Sidebar).
    fn close(&mut self, _: &ClosePreview, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_row.is_some() {
            self.close_search(window, cx);
            return;
        }
        cx.emit(PreviewEvent::Close);
    }

    fn show(&mut self, preview: Preview, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Self::view_of(&preview, self.form, self.mark.as_ref(), window, cx);
        self.preview = Some(preview);
        self.replace_shown(shown, window, cx);
    }

    /// Shows `preview`, the target read again, in place of what the preview shows. The view
    /// of a text keeps its scroll, and a Markdown file keeps its form.
    fn reshow(&mut self, preview: Preview, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.image_path() {
            forget_image(path, window, cx);
        }
        if self.preview.as_ref() == Some(&preview) {
            cx.notify();
            return;
        }
        // The editor of a text takes the new text itself. Every other view is made again.
        if let (Some(Shown::Text(editor)), Preview::Text { text, .. })
        | (Some(Shown::MarkdownSource(editor)), Preview::Markdown { text, .. }) =
            (&self.shown, &preview)
        {
            editor.update(cx, |editor, cx| {
                let scroll = editor.scroll_offset();
                editor.set_value(text.clone(), window, cx);
                // The mark stays on its line number and doesn't follow the text
                // (`docs/design.md`, Look).
                if let Some(mark) = &self.mark {
                    mark.place_cursor(editor, text, cx);
                }
                editor.set_scroll_offset(scroll, cx);
            });
            self.show_search_note(cx);
        } else {
            let shown = Self::view_of(&preview, self.form, self.mark.as_ref(), window, cx);
            if let (Some(Shown::Markdown(old)), Some(Shown::Markdown(new))) = (&self.shown, &shown)
            {
                let top = old.read(cx).scroll_top(cx);
                new.update(cx, |new, cx| new.keep_scroll(top, cx));
            }
            self.replace_shown(shown, window, cx);
        }
        self.preview = Some(preview);
        cx.notify();
    }

    /// The Kit view of `preview`, with a Markdown file in `form`, and with the line of `mark`
    /// marked in a text.
    fn view_of(
        preview: &Preview,
        form: MarkdownForm,
        mark: Option<&Mark>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Shown> {
        let mut editor = |text: &str, language: &str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                EditorState::new(window, cx)
                    // The preview's Search row drives Kit's search in place of Kit's own panel
                    // (`docs/design.md`, Sidebar).
                    .searchable(false)
                    .language(language.to_string())
                    // Kit draws the guides in its border color, the sheet's, so they would
                    // show nowhere but as stripes across the marked line's gray.
                    .indent_guides(false)
                    // The fold column would stand between the sheet's padding and the line
                    // numbers, and the preview is read-only.
                    .folding(false)
                    .default_value(text.to_string())
            })
        };
        let shown = match preview {
            Preview::Text { text, language } => Some(Shown::Text(editor(text, language, cx))),
            Preview::Diff(patch) => match DiffFile::parse(patch) {
                Ok(files) => {
                    let mode = mode_of(settings::diff_form(cx));
                    Some(Shown::Diff(
                        cx.new(|cx| DiffState::new(files, cx).with_mode(mode)),
                    ))
                }
                // Kit can't read some patches, such as the combined diff of a conflict, so
                // they show as text.
                Err(_) => Some(Shown::Text(editor(patch, "diff", cx))),
            },
            Preview::Markdown { text, images } => match form {
                MarkdownForm::Rendered => {
                    let view = cx.new(|cx| MarkdownView::new(text, images, cx));
                    // The subscription ends with the view, when the preview shows something else.
                    cx.subscribe_in(&view, window, Self::follow_link).detach();
                    Some(Shown::Markdown(view))
                }
                MarkdownForm::Source => {
                    Some(Shown::MarkdownSource(editor(text, MARKDOWN_LANGUAGE, cx)))
                }
            },
            Preview::Image(_) | Preview::Message(_) => None,
        };
        if let (
            Some(mark),
            Some(Shown::Text(editor) | Shown::MarkdownSource(editor)),
            Preview::Text { text, .. } | Preview::Markdown { text, .. },
        ) = (mark, &shown, preview)
        {
            editor.update(cx, |editor, cx| mark.show_in(editor, text, cx));
        }
        shown
    }

    /// Shows `shown`, and moves the keyboard into it when the preview had the keyboard. The
    /// Search row searched the text that goes, so it closes.
    fn replace_shown(&mut self, shown: Option<Shown>, window: &mut Window, cx: &mut Context<Self>) {
        let had_keyboard = self.focus_handle.contains_focused(window, cx);
        self.search_row = None;
        self.shown = shown;
        if had_keyboard {
            self.keyboard_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn render_body(&self, cx: &App) -> AnyElement {
        let dim = look::hsla(look::theme(cx).dim);
        match (&self.shown, &self.preview) {
            (Some(Shown::Text(editor) | Shown::MarkdownSource(editor)), _) => div()
                // Kit pads its editor by its own numbers, so the editor reaches past the body by
                // them, and the numbers start and the text wraps at the body's edges
                // (`docs/design.md`, Look).
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-KIT_EDITOR_GUTTER_PADDING))
                .right(px(-KIT_EDITOR_PADDING_X))
                .child(
                    Editor::new(editor)
                        .readonly(true)
                        // A text file sits straight on the sheet, with no box of Kit's around
                        // it (`docs/design.md`, Sidebar).
                        .appearance(false)
                        // The numbers stand as far from the text as in the search in files.
                        .gutter_style(GutterStyle::default().with_gap(px(ROW_GAP)))
                        .size_full(),
                )
                .into_any_element(),
            (Some(Shown::Markdown(view)), _) => view.clone().into_any_element(),
            (Some(Shown::Diff(diff)), _) => Diff::new(diff)
                // Kit's frame has the sheet's color, so it would show nothing and only take room
                // from the diff.
                .border_0()
                // The sheet's title row names the file already (`docs/design.md`, Look).
                .header_visible(false)
                .size_full()
                .into_any_element(),
            (None, Some(Preview::Image(path))) => img(path.clone())
                .object_fit(ObjectFit::ScaleDown)
                .with_fallback(move || message("This image can't be shown.", dim))
                // Inset on every side, because GPUI keeps the image's own aspect ratio for
                // the element, and a square image in a full-size element grew past the
                // bottom of the preview.
                .absolute()
                .inset_0()
                .size_full()
                .into_any_element(),
            (None, Some(Preview::Message(text))) => message(text.clone(), dim),
            // The view of a text, Rendered Markdown or a diff is made after the preview arrives.
            (
                None,
                None | Some(Preview::Text { .. } | Preview::Diff(_) | Preview::Markdown { .. }),
            ) => message("Loading…", dim),
        }
    }
}

/// A message of the preview, such as "The file was deleted.", in dim text in the middle of the
/// body (`docs/design.md`, Look).
fn message(text: impl Into<SharedString>, dim: Hsla) -> AnyElement {
    div()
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

/// The pill of a preview's `action`, with `key` after its label.
fn pill(
    preview::Action { command, label }: preview::Action,
    key: Option<&KeyLabel>,
    this: &Entity<PreviewView>,
    theme: &Theme,
    cx: &App,
) -> impl IntoElement + use<> {
    // The preview closes and switches through its own entity, so these pills work whichever
    // element has the keyboard. A click in the sidebar gives it the keyboard with the preview
    // open, and an action dispatched from there misses the preview.
    let this = this.clone();
    look::pill(label, key, theme, cx)
        .id(label)
        .debug_selector(move || format!("preview-{label}"))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if command == Command::ClosePreview {
                this.update(cx, |_, cx| cx.emit(PreviewEvent::Close));
            } else if command == Command::ToggleMarkdownSource {
                this.update(cx, |this, cx| this.switch_markdown(window, cx));
            } else if command == Command::ToggleSideBySideDiff {
                this.update(cx, PreviewView::switch_diff);
            } else {
                window.dispatch_action(actions::action(command).boxed_clone(), cx);
            }
            cx.stop_propagation();
        })
}

impl Focusable for PreviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PreviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Kit reads its font size from its own theme, so the preview hands it the size every
        // time, as a change to the font size or the config file may come while it is open.
        kit::follow_look(cx);
        let theme = look::theme(cx).clone();
        let this = cx.entity();
        let keyed = |action: preview::Action| {
            let key = actions::shown_key(
                actions::action(action.command).as_ref(),
                &self.focus_handle,
                window,
            );
            (action, key)
        };
        let (close, close_key) = keyed(preview::TITLE_ROW_ACTION);
        let row: Vec<_> = preview::row_of_actions(self.switch(cx))
            .map(keyed)
            .collect();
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
                    .child(
                        // Two spacers of one share put the name in the middle. The right one
                        // holds "Close" and never shrinks below it, so a long folder gives way
                        // and "Close" stays at the row's end.
                        div()
                            .debug_selector(|| "preview-title-row".into())
                            .flex_none()
                            .h(px(look::scaled(PREVIEW_BAR_HEIGHT, cx)))
                            .px(px(CORNER_PILL_INSET))
                            .flex()
                            .items_center()
                            .child(div().flex_1())
                            .child(
                                div()
                                    .debug_selector(|| "preview-title".into())
                                    .min_w_0()
                                    .flex()
                                    .gap(px(NAME_FOLDER_GAP))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(
                                        div()
                                            .debug_selector(|| "preview-name".into())
                                            .flex_none()
                                            .font_weight(FILE_NAME_WEIGHT)
                                            .child(self.title_row.name.clone()),
                                    )
                                    .child(
                                        // The end of a path names the folder, so the start
                                        // gives way, as in the toolbar.
                                        div()
                                            .debug_selector(|| "preview-folder".into())
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis_start()
                                            .text_color(look::hsla(theme.dim))
                                            .child(self.title_row.folder.clone()),
                                    ),
                            )
                            .child(div().flex_1().flex().justify_end().child(pill(
                                close,
                                close_key.as_ref(),
                                &this,
                                &theme,
                                cx,
                            ))),
                    )
                    .children(self.search_row.as_ref().map(|row| {
                        // The field starts where the body's text starts, and "close" ends
                        // where the box of "Close" above it ends (`docs/design.md`, Look).
                        row.render(Self::step, Self::close_search, window, cx)
                            .pl(px(PADDING))
                            .pr(px(CORNER_PILL_INSET))
                    }))
                    // Absolute, so an image's own size can't stretch the preview. The rows
                    // above and below hold the body's space at its top and bottom.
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
                    .child(
                        div()
                            .debug_selector(|| "preview-actions".into())
                            .flex_none()
                            .h(px(look::scaled(PREVIEW_BAR_HEIGHT, cx)))
                            .child(container_query(move |room, window, cx| {
                                let widths = row.iter().map(|(action, key)| {
                                    look::pill_widths(action.label, key.as_ref(), window, cx)
                                });
                                let room = f32::from(room.width) - 2. * PADDING;
                                let keys = preview::row_shows_keys(widths, PILL_GAP, room);
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(PILL_GAP))
                                    .children(row.into_iter().map(|(action, key)| {
                                        let key = key.as_ref().filter(|_| keys);
                                        pill(action, key, &this, &theme, cx)
                                    }))
                            })),
                    ),
            )
            .size_full()
    }
}
