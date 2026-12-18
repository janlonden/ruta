//! What the preview shows, kept current with the disk, from `docs/design.md`, sections
//! "Sidebar" and "Rendered Markdown". This module is in the shell. It loads the file or the
//! diff off the main thread, reads it again when it changes, and follows the links of Rendered
//! Markdown. It holds no view, so a test runs it on a folder without a window.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use gpui::{Context, EventEmitter, Task, prelude::*};

use crate::markdown::link::{self, Link};
use crate::position::Position;
use crate::preview::{self, BodyChange, Header, Load, MarkdownForm, Preview};
use crate::sidebar::Target;
use crate::watch;

/// How long the preview waits after its file changes before it reads the file again, because
/// an editor or an agent may write it in several steps.
pub(crate) const SETTLE: Duration = Duration::from_millis(100);

/// Starts the watch of the file at a path. The app's is `watch::file_folder`, and a test passes
/// one that it holds back until it has written the file.
type StartWatch = Rc<dyn Fn(PathBuf) -> BoxFuture<'static, watch::FileWatch>>;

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
    /// The root of the file tree, which the header shows the path from.
    root: PathBuf,
    target: Target,
    header: Header,
    /// `None` while the file or the diff loads.
    preview: Option<Preview>,
    /// The form that a Markdown file shows in. It lasts while the file is in the preview, also
    /// while the preview says that the file was deleted (`docs/design.md`, Rendered Markdown).
    form: MarkdownForm,
    /// The place that a link named, which the preview marks until it closes.
    at: Option<Position>,
    /// How long the content waits after a change of the file before it reads the file again.
    settle: Duration,
    start_watch: StartWatch,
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
        let start_watch: StartWatch =
            Rc::new(|path| async move { watch::file_folder(&path) }.boxed());
        PreviewContent::with_watch(target, at, root, settle, start_watch, cx)
    }

    /// The content that `new` describes, with `start_watch` to watch each file it shows.
    fn with_watch(
        target: Target,
        at: Option<Position>,
        root: &Path,
        settle: Duration,
        start_watch: StartWatch,
        cx: &mut Context<Self>,
    ) -> PreviewContent {
        let mut content = PreviewContent {
            root: root.to_path_buf(),
            header: Header::of(&target, root),
            target,
            preview: None,
            form: MarkdownForm::opening(at),
            at,
            settle,
            start_watch,
            loading: Task::ready(()),
            following: Task::ready(()),
            watching: Task::ready(()),
        };
        content.start(cx);
        content
    }

    /// What the preview shows, once it has loaded.
    pub(crate) fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    pub(crate) fn header(&self) -> &Header {
        &self.header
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
        self.show_markdown_form(form.switched())
    }

    /// Shows a Markdown file in `form`, and returns what that does to the body. The caller
    /// knows that the preview shows a Markdown file in the other form.
    #[must_use]
    pub(crate) fn show_markdown_form(&mut self, form: MarkdownForm) -> BodyChange {
        self.form = form;
        BodyChange::View
    }

    /// Shows `target` in place of what the preview shows, once it loads in the background.
    fn open(&mut self, target: Target, cx: &mut Context<Self>) {
        self.header = Header::of(&target, &self.root);
        self.target = target;
        self.at = None;
        self.form = MarkdownForm::opening(None);
        self.preview = None;
        cx.emit(ContentEvent::Body(BodyChange::View));
        self.start(cx);
    }

    /// Reads the target for the first time, and starts the watch of a file beside the read, so
    /// the file shows without waiting for the watch.
    fn start(&mut self, cx: &mut Context<Self>) {
        let Target::File(path) = &self.target else {
            self.watching = Task::ready(());
            self.load(Load::Open, cx);
            return;
        };
        let path = path.clone();
        let target = self.target.clone();
        let root = self.root.clone();
        let (send_stamp, first_stamp) = oneshot::channel();
        let read = cx.background_spawn({
            let path = path.clone();
            async move {
                // The stamp comes before the read, so a write during the read counts as a change.
                // The send fails only once the watch failed, and then nothing compares the stamp.
                send_stamp.send(watch::FileStamp::read(&path)).ok();
                preview::load(&target, &root, Load::Open)
            }
        });
        self.show(read, cx);
        self.watch(path, first_stamp, cx);
    }

    /// Reads the target off the main thread, and shows it.
    fn load(&mut self, load: Load, cx: &mut Context<Self>) {
        let target = self.target.clone();
        let root = self.root.clone();
        let read = cx.background_spawn(async move { preview::load(&target, &root, load) });
        self.show(read, cx);
    }

    /// Shows what `read` gives, and says what that does to the body.
    fn show(&mut self, read: Task<Preview>, cx: &mut Context<Self>) {
        self.loading = cx.spawn(async move |this, cx| {
            let preview = read.await;
            // The update fails only once the preview is closed, and then nothing shows it.
            this.update(cx, |this, cx| {
                let change = preview::reload(this.preview.as_ref(), &preview, this.form);
                this.preview = Some(preview);
                cx.emit(ContentEvent::Body(change));
            })
            .ok();
        });
    }

    /// Watches the file at `path`, and reads it again when it changes on disk
    /// (`docs/design.md`, Sidebar). A change between `first_stamp`, which the first read sends
    /// before it starts, and the moment the watch is ready may give no event, so the stamps
    /// show it. A diff is read again when the changes list updates instead.
    fn watch(
        &mut self,
        path: PathBuf,
        first_stamp: oneshot::Receiver<Option<watch::FileStamp>>,
        cx: &mut Context<Self>,
    ) {
        let settle = self.settle;
        let starting = (self.start_watch)(path.clone());
        self.watching = cx.spawn(async move |this, cx| {
            let ((watcher, mut events), stamp) = cx
                .background_spawn({
                    let path = path.clone();
                    async move { (starting.await, watch::FileStamp::read(&path)) }
                })
                .await;
            // Without a watch the preview keeps what it shows (`docs/design.md`, Sidebar).
            let Ok(_watcher) = watcher else {
                return;
            };
            let executor = cx.background_executor().clone();
            let start_timer = || executor.timer(settle);
            let reload = |this: &mut Self, cx: &mut Context<Self>| this.load(Load::Reload, cx);
            // The first read always sends its stamp, and an error here only reads the file again.
            if first_stamp.await != Ok(stamp) {
                watch::settle(&mut events, start_timer).await;
                if this.update(cx, reload).is_err() {
                    return;
                }
            }
            while watch::next_change(
                &mut events,
                |event| watch::is_about(event, &path),
                start_timer,
            )
            .await
            {
                if this.update(cx, reload).is_err() {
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
        let file = self.header.path.clone();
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
