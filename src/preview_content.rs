//! What the preview shows, kept current with the disk, from `docs/design.md`, sections
//! "Sidebar" and "Rendered Markdown". This module is in the shell. It loads the file or the
//! diff off the main thread, reads it again when it changes, and follows the links of Rendered
//! Markdown. It holds no view, so a test runs it on a folder without a window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, EventEmitter, Task, prelude::*};

use crate::markdown::link::{self, Link};
use crate::position::Position;
use crate::preview::{self, BodyChange, Load, MarkdownForm, Preview, TitleRow};
use crate::sidebar::Target;
use crate::watch;

/// How long the preview waits after its file changes before it reads the file again, because
/// an editor or an agent may write it in several steps.
pub(crate) const SETTLE: Duration = Duration::from_millis(100);

/// What the content asks of the view that shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ContentEvent {
    /// The content changed, and the preview's body changes with it.
    Body(BodyChange),
    /// A link leads to this URL, which opens in the system's app for it.
    OpenUrl(String),
    /// A link leads to this folder, which opens in the file manager.
    OpenFolder(PathBuf),
    /// A link leads to the heading with this anchor in the Markdown file that shows.
    ScrollToHeading(String),
}

/// The file or the change that the preview shows, with the tasks that read it behind it.
pub(crate) struct PreviewContent {
    /// The root of the file tree, which the title row shows the path from.
    root: PathBuf,
    target: Target,
    title_row: TitleRow,
    /// `None` while the file or the diff loads.
    preview: Option<Preview>,
    /// The form that a Markdown file shows in. It lasts while the file is in the preview, also
    /// while the preview says that the file was deleted (`docs/design.md`, Rendered Markdown).
    form: MarkdownForm,
    /// The place that a link named, which the preview marks until it closes.
    at: Option<Position>,
    /// How long the content waits after a change of the file before it reads the file again.
    settle: Duration,
    loading: Task<()>,
    /// The link being followed, while the file system says what is at its path.
    following: Task<()>,
    /// The watch of the file, which ends when the content goes or shows another file.
    watching: Task<()>,
}

impl EventEmitter<ContentEvent> for PreviewContent {}

impl PreviewContent {
    /// The content of `target`, which loads in the background, marked at `at`. After a change
    /// of the file it waits for `settle` before it reads the file again.
    pub(crate) fn new(
        target: Target,
        at: Option<Position>,
        root: &Path,
        settle: Duration,
        cx: &mut Context<Self>,
    ) -> PreviewContent {
        let mut content = PreviewContent {
            root: root.to_path_buf(),
            title_row: TitleRow::of(&target, root),
            target,
            preview: None,
            form: MarkdownForm::opening(at),
            at,
            settle,
            loading: Task::ready(()),
            following: Task::ready(()),
            watching: Task::ready(()),
        };
        content.load(Load::Open, cx);
        content.watch(cx);
        content
    }

    /// What the preview shows, once it has loaded.
    pub(crate) fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    pub(crate) fn title_row(&self) -> &TitleRow {
        &self.title_row
    }

    /// The line and the column that a link named.
    pub(crate) fn marked_at(&self) -> Option<Position> {
        self.at
    }

    /// The source text of a text or a Markdown file, or `None` while the preview shows neither.
    pub(crate) fn source_text(&self) -> Option<&str> {
        match self.preview.as_ref()? {
            Preview::Text { text, .. } | Preview::Markdown { text, .. } => Some(text),
            Preview::Image(_) | Preview::Diff(_) | Preview::Message(_) => None,
        }
    }

    /// The form that a Markdown file shows in.
    pub(crate) fn form(&self) -> MarkdownForm {
        self.form
    }

    /// The form of the Markdown file, or `None` while the preview shows no Markdown file.
    pub(crate) fn markdown_form(&self) -> Option<MarkdownForm> {
        match self.preview.as_ref()? {
            Preview::Markdown { .. } => Some(self.form),
            Preview::Text { .. } | Preview::Image(_) | Preview::Diff(_) | Preview::Message(_) => {
                None
            }
        }
    }

    /// Switches a Markdown file to the form it doesn't show in now, and returns what that does
    /// to the body. The switch lasts while the file is in the preview, because every file that
    /// the preview opens shows rendered (`docs/design.md`, Rendered Markdown).
    #[must_use]
    pub(crate) fn switch_markdown_form(&mut self) -> BodyChange {
        let Some(form) = self.markdown_form() else {
            return BodyChange::Nothing;
        };
        self.form = form.switched();
        BodyChange::View
    }

    /// Shows `target` in place of what the preview shows, once it loads in the background.
    fn open(&mut self, target: Target, cx: &mut Context<Self>) {
        self.title_row = TitleRow::of(&target, &self.root);
        self.target = target;
        self.at = None;
        self.form = MarkdownForm::opening(None);
        self.preview = None;
        cx.emit(ContentEvent::Body(BodyChange::View));
        self.load(Load::Open, cx);
        self.watch(cx);
    }

    /// Reads the target off the main thread, and says what that does to the body.
    fn load(&mut self, load: Load, cx: &mut Context<Self>) {
        let target = self.target.clone();
        let root = self.root.clone();
        self.loading = cx.spawn(async move |this, cx| {
            let preview = cx
                .background_spawn(async move { preview::load(&target, &root, load) })
                .await;
            // The update fails only once the preview is closed, and then nothing shows it.
            this.update(cx, |this, cx| {
                let change = preview::reload(this.preview.as_ref(), &preview, this.form);
                this.preview = Some(preview);
                cx.emit(ContentEvent::Body(change));
            })
            .ok();
        });
    }

    /// Watches the file, and reads it again when it changes on disk (`docs/design.md`,
    /// Sidebar). A diff is read again when the changes list updates instead.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let Target::File(path) = &self.target else {
            self.watching = Task::ready(());
            return;
        };
        let path = path.clone();
        let settle = self.settle;
        self.watching = cx.spawn(async move |this, cx| {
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
                || cx.background_executor().timer(settle),
            )
            .await
            {
                let reloads = this.update(cx, |this, cx| this.load(Load::Reload, cx));
                if reloads.is_err() {
                    break;
                }
            }
        });
    }

    /// Reads the diff again when the preview shows a change, because the changes list
    /// updated (`docs/design.md`, Sidebar).
    pub(crate) fn refresh_change(&mut self, cx: &mut Context<Self>) {
        match self.target {
            Target::Change(_) => self.load(Load::Reload, cx),
            Target::File(_) => {}
        }
    }

    /// Follows a link, as it is `written` in the Markdown file (`docs/design.md`, Rendered
    /// Markdown). A link to a file opens here, and any other link is the view's to carry out.
    /// Whether the path is a file or a folder is read in the background.
    pub(crate) fn follow_link(&mut self, written: &str, cx: &mut Context<Self>) {
        let written = written.to_string();
        let file = self.title_row.path.clone();
        self.following = cx.spawn(async move |this, cx| {
            let link = cx
                .background_spawn(async move { link::resolve(&written, &file, preview::found) })
                .await;
            // The update fails only once the preview is closed, and then nothing follows it.
            this.update(cx, |this, cx| match link {
                Link::File(path) | Link::Missing(path) => this.open(Target::File(path), cx),
                Link::Web(url) | Link::Other(url) => cx.emit(ContentEvent::OpenUrl(url)),
                Link::Folder(path) => cx.emit(ContentEvent::OpenFolder(path)),
                Link::Anchor(anchor) => cx.emit(ContentEvent::ScrollToHeading(anchor)),
            })
            .ok();
        });
    }
}

#[cfg(test)]
mod tests;
