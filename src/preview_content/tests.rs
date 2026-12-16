//! Tests of the preview's content on a scratch folder, without a window.

use std::cell::RefCell;

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::channel::oneshot;
use gpui::{Entity, TestAppContext};

use super::*;
use crate::git::{Area, Change};
use crate::testing::{self, write};

/// How long the content waits after a change in these tests.
const SHORT: Duration = Duration::from_millis(1);

/// The content with the events that it emitted and the test hasn't read.
struct Content {
    entity: Entity<PreviewContent>,
    events: UnboundedReceiver<ContentEvent>,
}

/// The content of `target` in the file tree rooted at `root`, marked at `at`, once it loaded.
fn open(target: Target, at: Option<Position>, root: &Path, cx: &mut TestAppContext) -> Content {
    let entity = cx.new(|cx| PreviewContent::new(target, at, root, SHORT, cx));
    loaded(entity, cx)
}

/// The content of `entity`, which was made just now, once it loaded.
fn loaded(entity: Entity<PreviewContent>, cx: &mut TestAppContext) -> Content {
    cx.executor().allow_parking();
    let events = cx.events(&entity);
    let mut content = Content { entity, events };
    assert_eq!(content.preview(cx), None);
    cx.run_until_parked();
    assert_eq!(
        content.every_event(),
        [ContentEvent::Body(BodyChange::View)]
    );
    content
}

/// The content of the file `name` in `folder`, once it loaded.
fn open_file(folder: &Path, name: &str, cx: &mut TestAppContext) -> Content {
    open(Target::File(folder.join(name)), None, folder, cx)
}

/// The watches that a content started and that aren't ready. A watch that a test makes ready
/// reports no change, so what the content then shows comes from the start of the watch. The
/// system's own watch may report a write that came before it.
#[derive(Clone, Default)]
struct HeldWatches(Rc<RefCell<Vec<oneshot::Sender<()>>>>);

impl HeldWatches {
    /// The content of the file `name` in `folder`, once it loaded and while its watch isn't
    /// ready.
    fn open_file(&self, folder: &Path, name: &str, cx: &mut TestAppContext) -> Content {
        let held = self.0.clone();
        let start_watch: StartWatch = Rc::new(move |_| {
            let (make_ready, ready) = oneshot::channel();
            held.borrow_mut().push(make_ready);
            async move {
                ready.await.unwrap();
                let (sender, events) = unbounded();
                (notify::recommended_watcher(sender), events)
            }
            .boxed()
        });
        let target = Target::File(folder.join(name));
        let entity =
            cx.new(|cx| PreviewContent::with_watch(target, None, folder, SHORT, start_watch, cx));
        loaded(entity, cx)
    }

    /// Makes the watch of the file that the content shows ready, and runs the app until the
    /// content has nothing more to do.
    fn make_ready(&self, cx: &mut TestAppContext) {
        let make_ready = self.0.borrow_mut().pop().unwrap();
        make_ready.send(()).unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(SHORT);
        cx.run_until_parked();
    }
}

impl Content {
    fn preview(&self, cx: &TestAppContext) -> Option<Preview> {
        self.entity
            .read_with(cx, |content, _| content.preview().cloned())
    }

    /// The source text of the text or the Markdown file that the content shows.
    fn text(&self, cx: &TestAppContext) -> Option<String> {
        self.entity
            .read_with(cx, |content, _| content.source_text().map(String::from))
    }

    fn form(&self, cx: &TestAppContext) -> Option<MarkdownForm> {
        self.entity
            .read_with(cx, |content, _| content.markdown_form())
    }

    fn path(&self, cx: &TestAppContext) -> PathBuf {
        self.entity
            .read_with(cx, |content, _| content.title_row().path.clone())
    }

    /// The events since the last read. The watcher may report the write that came before the
    /// watch, and a reload that changes nothing says nothing about the test.
    fn events(&mut self) -> Vec<ContentEvent> {
        self.every_event()
            .into_iter()
            .filter(|event| *event != ContentEvent::Body(BodyChange::Nothing))
            .collect()
    }

    /// The events since the last read, with one `ContentEvent::Body` for each time that the
    /// content read its file.
    fn every_event(&mut self) -> Vec<ContentEvent> {
        std::iter::from_fn(|| self.events.try_recv().ok()).collect()
    }

    fn switch_form(&self, cx: &mut TestAppContext) -> BodyChange {
        self.entity
            .update(cx, |content, _| content.switch_markdown_form())
    }

    /// Follows `link` until the content has nothing more to do, and returns its events.
    fn follow(&mut self, link: &str, cx: &mut TestAppContext) -> Vec<ContentEvent> {
        self.entity
            .update(cx, |content, cx| content.follow_link(link, cx));
        cx.run_until_parked();
        self.events()
    }

    /// Waits until the content shows `preview` after a change on disk.
    fn wait_for_preview(&self, preview: &Preview, cx: &mut TestAppContext) {
        wait_for(&format!("the content shows {preview:?}"), cx, |cx| {
            self.preview(cx).as_ref() == Some(preview)
        });
    }

    /// Waits until the content shows the source text `text` after a change on disk.
    fn wait_for_text(&self, text: &str, cx: &mut TestAppContext) {
        wait_for(&format!("the content shows {text:?}"), cx, |cx| {
            self.text(cx).as_deref() == Some(text)
        });
    }
}

/// Runs the app until a condition that git or the file watcher makes true holds. The clock
/// moves too, so the wait after a change ends.
fn wait_for(
    what: &str,
    cx: &mut TestAppContext,
    mut condition: impl FnMut(&mut TestAppContext) -> bool,
) {
    testing::wait_for(what, || {
        cx.executor().advance_clock(SHORT);
        cx.run_until_parked();
        condition(cx)
    });
}

fn message(text: &str) -> Preview {
    Preview::Message(text.into())
}

#[gpui::test]
fn a_file_opens_and_shows_its_text(cx: &mut TestAppContext) {
    let folder = testing::folder("content-open");
    write(&folder, "src/a.txt", "a\n");
    let content = open_file(&folder, "src/a.txt", cx);
    assert_eq!(
        content.preview(cx),
        Some(Preview::Text {
            text: "a\n".into(),
            language: "txt".into(),
        })
    );
    assert_eq!(content.path(cx), folder.join("src/a.txt"));
    assert_eq!(content.form(cx), None);
}

#[gpui::test]
fn a_write_to_the_file_gives_the_same_view_new_text(cx: &mut TestAppContext) {
    let folder = testing::folder("content-write");
    write(&folder, "a.txt", "a\n");
    let mut content = open_file(&folder, "a.txt", cx);
    write(&folder, "a.txt", "b\n");
    content.wait_for_text("b\n", cx);
    assert_eq!(content.events(), [ContentEvent::Body(BodyChange::Text)]);
}

#[gpui::test]
fn a_deleted_file_says_so_and_shows_again_once_it_is_written(cx: &mut TestAppContext) {
    let folder = testing::folder("content-delete");
    write(&folder, "a.txt", "a\n");
    let mut content = open_file(&folder, "a.txt", cx);
    std::fs::remove_file(folder.join("a.txt")).unwrap();
    content.wait_for_preview(&message("The file was deleted."), cx);
    assert_eq!(content.events(), [ContentEvent::Body(BodyChange::View)]);
    write(&folder, "a.txt", "b\n");
    content.wait_for_text("b\n", cx);
    assert_eq!(content.events(), [ContentEvent::Body(BodyChange::View)]);
}

#[gpui::test]
fn a_deleted_markdown_file_shows_again_in_the_form_it_had(cx: &mut TestAppContext) {
    for form in [MarkdownForm::Rendered, MarkdownForm::Source] {
        let folder = testing::folder("content-delete-markdown");
        write(&folder, "a.md", "# A\n");
        let content = open_file(&folder, "a.md", cx);
        if form == MarkdownForm::Source {
            content.switch_form(cx);
        }
        std::fs::remove_file(folder.join("a.md")).unwrap();
        content.wait_for_preview(&message("The file was deleted."), cx);
        assert_eq!(content.form(cx), None);
        write(&folder, "a.md", "# B\n");
        content.wait_for_text("# B\n", cx);
        assert_eq!(content.form(cx), Some(form));
    }
}

#[gpui::test]
fn a_markdown_file_opened_at_a_line_shows_as_source(cx: &mut TestAppContext) {
    let folder = testing::folder("content-line");
    write(&folder, "a.md", "# A\n\nB\n");
    let at = Position {
        line: 3,
        column: None,
    };
    let content = open(Target::File(folder.join("a.md")), Some(at), &folder, cx);
    assert_eq!(content.form(cx), Some(MarkdownForm::Source));
    let marked = content
        .entity
        .read_with(cx, |content, _| content.marked_at());
    assert_eq!(marked, Some(at));
}

#[gpui::test]
fn the_switch_turns_rendered_markdown_into_source_and_back(cx: &mut TestAppContext) {
    let folder = testing::folder("content-switch");
    write(&folder, "a.md", "# A\n");
    let content = open_file(&folder, "a.md", cx);
    assert_eq!(content.form(cx), Some(MarkdownForm::Rendered));
    assert_eq!(content.switch_form(cx), BodyChange::View);
    assert_eq!(content.form(cx), Some(MarkdownForm::Source));
    assert_eq!(content.switch_form(cx), BodyChange::View);
    assert_eq!(content.form(cx), Some(MarkdownForm::Rendered));
}

#[gpui::test]
fn the_switch_does_nothing_on_a_text_file(cx: &mut TestAppContext) {
    let folder = testing::folder("content-no-switch");
    write(&folder, "a.txt", "a\n");
    let content = open_file(&folder, "a.txt", cx);
    assert_eq!(content.switch_form(cx), BodyChange::Nothing);
    assert_eq!(content.form(cx), None);
}

#[gpui::test]
fn a_new_list_of_changes_reads_a_diff_again(cx: &mut TestAppContext) {
    let repo = testing::repo("content-refresh-diff", &[("a.txt", "a\n")]);
    write(&repo, "a.txt", "a\nb\n");
    let change = Change {
        area: Area::Unstaged,
        path: "a.txt".into(),
        status: 'M',
        from: None,
        lines: None,
    };
    let mut content = open(Target::Change(change), None, &repo, cx);
    let shows_line = |content: &Content, line: &str, cx: &TestAppContext| matches!(content.preview(cx), Some(Preview::Diff(diff)) if diff.contains(line));
    assert!(shows_line(&content, "+b", cx));
    write(&repo, "a.txt", "a\nb\nc\n");
    content.entity.update(cx, PreviewContent::refresh_change);
    cx.run_until_parked();
    assert!(shows_line(&content, "+c", cx));
    assert_eq!(content.events(), [ContentEvent::Body(BodyChange::View)]);
}

#[gpui::test]
fn a_new_list_of_changes_leaves_a_file(cx: &mut TestAppContext) {
    let folder = testing::folder("content-refresh-file");
    write(&folder, "a.txt", "a\n");
    let content = open_file(&folder, "a.txt", cx);
    // The clock stands still, so the watch reads nothing either.
    write(&folder, "a.txt", "b\n");
    content.entity.update(cx, PreviewContent::refresh_change);
    cx.run_until_parked();
    assert_eq!(content.text(cx).as_deref(), Some("a\n"));
}

#[gpui::test]
fn a_link_to_a_file_opens_it_and_watches_it(cx: &mut TestAppContext) {
    let folder = testing::folder("content-link-file");
    write(&folder, "a.md", "[b](docs/b.md)\n");
    write(&folder, "docs/b.md", "B\n");
    let mut content = open_file(&folder, "a.md", cx);
    content.switch_form(cx);
    // The first view is the one of the file that loads, and the second shows it.
    assert_eq!(
        content.follow("docs/b.md", cx),
        [
            ContentEvent::Body(BodyChange::View),
            ContentEvent::Body(BodyChange::View)
        ]
    );
    assert_eq!(content.path(cx), folder.join("docs/b.md"));
    assert_eq!(content.text(cx).as_deref(), Some("B\n"));
    assert_eq!(content.form(cx), Some(MarkdownForm::Rendered));
    write(&folder, "docs/b.md", "C\n");
    content.wait_for_text("C\n", cx);
}

#[gpui::test]
fn a_followed_link_drops_the_marked_line(cx: &mut TestAppContext) {
    let folder = testing::folder("content-link-mark");
    write(&folder, "a.md", "[b](b.md)\n");
    write(&folder, "b.md", "B\n");
    let at = Position {
        line: 1,
        column: None,
    };
    let mut content = open(Target::File(folder.join("a.md")), Some(at), &folder, cx);
    content.follow("b.md", cx);
    let marked = content
        .entity
        .read_with(cx, |content, _| content.marked_at());
    assert_eq!(marked, None);
}

#[gpui::test]
fn a_link_to_a_missing_file_says_that_it_doesnt_exist(cx: &mut TestAppContext) {
    let folder = testing::folder("content-link-missing");
    write(&folder, "a.md", "[gone](gone.md)\n");
    let mut content = open_file(&folder, "a.md", cx);
    content.follow("gone.md", cx);
    assert_eq!(
        content.preview(cx),
        Some(message("The file `gone.md` doesn't exist."))
    );
}

#[gpui::test]
fn a_link_to_anything_but_a_file_is_reported_and_opens_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("content-link-reported");
    write(&folder, "a.md", "# A\n");
    write(&folder, "docs/b.md", "B\n");
    let mut content = open_file(&folder, "a.md", cx);
    for (link, event) in [
        ("docs", ContentEvent::OpenFolder(folder.join("docs"))),
        (
            "https://example.com/a",
            ContentEvent::OpenUrl("https://example.com/a".into()),
        ),
        (
            "mailto:a@example.com",
            ContentEvent::OpenUrl("mailto:a@example.com".into()),
        ),
        ("#a", ContentEvent::ScrollToHeading("a".into())),
    ] {
        assert_eq!(content.follow(link, cx), [event]);
    }
    // The test platform panics when asked to open a folder, and records a URL.
    assert_eq!(cx.opened_url(), None);
    assert_eq!(content.path(cx), folder.join("a.md"));
    assert_eq!(content.text(cx).as_deref(), Some("# A\n"));
}

#[gpui::test]
fn a_write_before_the_watch_is_ready_shows_once_it_is(cx: &mut TestAppContext) {
    let folder = testing::folder("content-early-write");
    write(&folder, "a.txt", "a\n");
    let watches = HeldWatches::default();
    let mut content = watches.open_file(&folder, "a.txt", cx);
    write(&folder, "a.txt", "a\nb\n");
    cx.run_until_parked();
    assert_eq!(content.text(cx).as_deref(), Some("a\n"));
    watches.make_ready(cx);
    assert_eq!(content.text(cx).as_deref(), Some("a\nb\n"));
    assert_eq!(content.events(), [ContentEvent::Body(BodyChange::Text)]);
}

#[gpui::test]
fn an_image_written_before_the_watch_is_ready_is_read_again_once(cx: &mut TestAppContext) {
    let folder = testing::folder("content-early-image");
    // The view decodes the image and not the content, so any bytes do.
    write(&folder, "a.png", "one");
    let watches = HeldWatches::default();
    let mut content = watches.open_file(&folder, "a.png", cx);
    write(&folder, "a.png", "another");
    watches.make_ready(cx);
    let image = folder.join("a.png");
    assert_eq!(
        content.every_event(),
        [ContentEvent::Body(BodyChange::Image(image))]
    );
}

#[gpui::test]
fn a_file_made_before_the_watch_is_ready_shows_once_it_is(cx: &mut TestAppContext) {
    let folder = testing::folder("content-early-file");
    let watches = HeldWatches::default();
    let content = watches.open_file(&folder, "a.txt", cx);
    assert_eq!(
        content.preview(cx),
        Some(message("The file `a.txt` doesn't exist."))
    );
    write(&folder, "a.txt", "a\n");
    watches.make_ready(cx);
    assert_eq!(content.text(cx).as_deref(), Some("a\n"));
}

#[gpui::test]
fn a_file_deleted_before_the_watch_is_ready_says_so_once_it_is(cx: &mut TestAppContext) {
    let folder = testing::folder("content-early-delete");
    write(&folder, "a.txt", "a\n");
    let watches = HeldWatches::default();
    let content = watches.open_file(&folder, "a.txt", cx);
    std::fs::remove_file(folder.join("a.txt")).unwrap();
    watches.make_ready(cx);
    assert_eq!(content.preview(cx), Some(message("The file was deleted.")));
}

#[gpui::test]
fn a_write_before_the_watch_of_a_followed_link_is_ready_shows_once_it_is(cx: &mut TestAppContext) {
    let folder = testing::folder("content-early-link");
    write(&folder, "a.md", "[b](b.md)\n");
    write(&folder, "b.md", "B\n");
    let watches = HeldWatches::default();
    let mut content = watches.open_file(&folder, "a.md", cx);
    watches.make_ready(cx);
    content.follow("b.md", cx);
    write(&folder, "b.md", "B\nC\n");
    watches.make_ready(cx);
    assert_eq!(content.text(cx).as_deref(), Some("B\nC\n"));
}

#[gpui::test]
fn a_file_that_didnt_change_is_read_once_when_it_opens(cx: &mut TestAppContext) {
    let folder = testing::folder("content-read-once");
    write(&folder, "a.txt", "a\n");
    write(&folder, "a.md", "[b](b.md)\n");
    write(&folder, "b.md", "B\n");
    write(&folder, "a.png", "one");
    let watches = HeldWatches::default();
    for name in ["a.txt", "a.png", "missing.txt", "a.md"] {
        let mut content = watches.open_file(&folder, name, cx);
        watches.make_ready(cx);
        assert_eq!(content.every_event(), [], "{name}");
        if name == "a.md" {
            content.follow("b.md", cx);
            watches.make_ready(cx);
            assert_eq!(content.every_event(), [], "b.md");
        }
    }
}
