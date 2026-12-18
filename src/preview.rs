//! What the preview shows for a file or a change: text, Rendered Markdown, an image, a diff or
//! a message, and what a reload, Find and Esc do to it. This module is in the pure core, and
//! `preview/read.rs` in the edge reads the file or runs git.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dragged_width::Limits;
use crate::git;
use crate::markdown::Images;
use crate::position::Position;
use crate::sidebar::Target;

mod read;

pub(crate) use read::{found, load};

/// The editor view handles text up to about 50,000 lines, so larger files get a message.
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_LINES: usize = 50_000;

/// The extensions of a file that opens as Rendered Markdown, in lower case (`docs/design.md`,
/// Rendered Markdown). `.mdx` isn't one, as its JSX shows as source.
const MARKDOWN_EXTENSIONS: [&str; 2] = ["md", "markdown"];

/// The extensions that GPUI's `img` element decodes, each with a format of the `image` crate
/// that gpui-pre turns on. AVIF has no decoder on, and `img` can't reach the TGA decoder
/// (`docs/facts.md`, GPUI).
const IMAGE_EXTENSIONS: [&str; 20] = [
    "jpg", "jpeg", "png", "gif", "webp", "tif", "tiff", "dds", "bmp", "ico", "hdr", "exr", "pbm",
    "pam", "ppm", "pgm", "ff", "farbfeld", "qoi", "svg",
];

/// Why the preview reads its file or its diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Load {
    /// The preview opens it.
    Open,
    /// The file changed on disk, or the changes list updated, while the preview shows it.
    Reload,
}

/// What the preview shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Preview {
    /// Source text, with a language token for the highlighter: the extension, or the file
    /// name when it has none.
    Text {
        text: String,
        language: String,
    },
    /// Rendered Markdown, from the file's source text and its images.
    Markdown {
        text: String,
        images: Images,
    },
    Image(PathBuf),
    /// A unified diff from git.
    Diff(String),
    /// Why there is nothing to show.
    Message(String),
}

impl Preview {
    /// The path of the image file that the preview shows, or `None` when it shows no image.
    pub(crate) fn image_path(&self) -> Option<&Path> {
        match self {
            Preview::Image(path) => Some(path),
            Preview::Text { .. }
            | Preview::Markdown { .. }
            | Preview::Diff(_)
            | Preview::Message(_) => None,
        }
    }
}

/// The size that GPUI draws an image at, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImageSize {
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl ImageSize {
    /// The size that GPUI draws the image file at `path` at, from the `width` and `height` in
    /// pixels of GPUI's decode of it. GPUI draws a pixel of an image as a logical pixel, and
    /// rasterizes an SVG at `svg_scale` times the size that the file declares, for smooth
    /// edges, so it draws the SVG at that declared size.
    #[must_use]
    pub(crate) fn drawn(path: &Path, width: u32, height: u32, svg_scale: f32) -> ImageSize {
        let scale = if has_extension(path, &["svg"]) {
            svg_scale
        } else {
            1.
        };
        ImageSize {
            width: width as f32 / scale,
            height: height as f32 / scale,
        }
    }
}

/// The room that the grid gives the preview's sheet, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SheetRoom {
    /// The sheet's width for a text file, which every other preview gets too.
    pub(crate) usual: f32,
    /// The grid's width less the sheet's margin at each side.
    pub(crate) widest: f32,
    /// The height of the sheet's body, between its header and its footer.
    pub(crate) body_height: f32,
    /// The space at each side of the sheet's body.
    pub(crate) body_padding: f32,
}

/// What the sheet's width fits (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SheetFit {
    /// The width of a text file, which an image gets before its decode and every preview
    /// without a width of its own gets too.
    Usual,
    /// An image of this size.
    Image(ImageSize),
    /// The grid, which a side-by-side diff takes up to the sheet's margins.
    Grid,
}

impl SheetRoom {
    /// The width of the sheet for a preview that fits `fit`. The sheet fits the width that an
    /// image is drawn at, plus the body's padding, and is never narrower than the usual sheet
    /// nor wider than the room. A side-by-side diff takes the whole room (`docs/design.md`,
    /// Look).
    #[must_use]
    pub(crate) fn sheet_width(self, fit: SheetFit) -> f32 {
        let fitted = match fit {
            SheetFit::Usual => 0.,
            SheetFit::Image(image) => self.drawn_width(image) + 2. * self.body_padding,
            SheetFit::Grid => self.widest,
        };
        fitted.max(self.usual).min(self.widest)
    }

    /// The width that GPUI draws `image` at in the widest body: its own width, scaled down to
    /// fit the body's height and width, as `ObjectFit::ScaleDown` does. An image without
    /// pixels is drawn at no width.
    fn drawn_width(self, image: ImageSize) -> f32 {
        if image.width <= 0. || image.height <= 0. {
            return 0.;
        }
        let widest_body = self.widest - 2. * self.body_padding;
        image
            .width
            .min(widest_body)
            .min(image.width * self.body_height / image.height)
    }
}

/// What the preview shows for the file at `path` that starts with `bytes`. The caller reads
/// at most one byte more than `MAX_TEXT_BYTES`, which is enough to tell that the file is too
/// large. `is_file` checks the disk for the local images of a Markdown file.
fn of_file(path: &Path, bytes: &[u8], is_file: impl Fn(&Path) -> bool) -> Preview {
    if git::marks_binary(bytes, 0) {
        return Preview::Message("This is a binary file.".into());
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    if bytes.len() as u64 > MAX_TEXT_BYTES || text.lines().count() > MAX_TEXT_LINES {
        return Preview::Message("The file is too large to show.".into());
    }
    if is_markdown(path) {
        let folder = path.parent().unwrap_or(Path::new(""));
        let images = Images::of(&text, folder, is_file);
        return Preview::Markdown { text, images };
    }
    let language = path
        .extension()
        .or_else(|| path.file_name())
        .map_or_default(|name| name.to_string_lossy().into_owned());
    Preview::Text { text, language }
}

/// What the preview shows for a file at `path` that doesn't exist: the target of a link in
/// Rendered Markdown when it opens (`docs/design.md`, Rendered Markdown), and a file that was
/// deleted while the preview showed it (`docs/design.md`, Sidebar).
fn of_missing(path: &Path, root: &Path, load: Load) -> Preview {
    match load {
        Load::Open => Preview::Message(format!(
            "The file `{}` doesn't exist.",
            shown_path(path, root).display()
        )),
        Load::Reload => Preview::Message("The file was deleted.".into()),
    }
}

/// `path` relative to `root`, or the whole path for a file outside it.
fn shown_path<'a>(path: &'a Path, root: &Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}

/// What the preview shows for the unified diff of a change.
fn of_diff(diff: String) -> Preview {
    if diff.is_empty() {
        Preview::Message("Git shows no differences for this file.".into())
    } else {
        Preview::Diff(diff)
    }
}

fn is_image(path: &Path) -> bool {
    has_extension(path, &IMAGE_EXTENSIONS)
}

fn is_markdown(path: &Path) -> bool {
    has_extension(path, &MARKDOWN_EXTENSIONS)
}

/// Whether the extension of `path`, in any case, is one of `extensions`.
fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().is_some_and(|extension| {
        extensions
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// How the preview shows a Markdown file. A file opens rendered unless a link names a line
/// (`docs/design.md`, Rendered Markdown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkdownForm {
    Rendered,
    Source,
}

impl MarkdownForm {
    /// The form that a Markdown file opens in: source when a link names a line `at`, because
    /// a line number counts lines of the source (`docs/design.md`, Rendered Markdown).
    #[must_use]
    pub(crate) fn opening(at: Option<Position>) -> MarkdownForm {
        match at {
            Some(_) => MarkdownForm::Source,
            None => MarkdownForm::Rendered,
        }
    }

    /// The form that the switch between rendered and source shows next.
    #[must_use]
    pub(crate) fn switched(self) -> MarkdownForm {
        match self {
            MarkdownForm::Rendered => MarkdownForm::Source,
            MarkdownForm::Source => MarkdownForm::Rendered,
        }
    }
}

/// What happens to the body of the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BodyChange {
    /// The body stays as it is.
    Nothing,
    /// The editor takes the new text. It keeps its scroll, and the mark stays on its line
    /// number (`docs/design.md`, Sidebar and Look).
    Text,
    /// The body gets a new view. Rendered Markdown keeps its scroll when it follows Rendered
    /// Markdown (`docs/design.md`, Rendered Markdown).
    View,
    /// The image at this path was read again or is gone, so the body gets a new view and
    /// GPUI's decode of the old file is dropped.
    Image(PathBuf),
}

/// What a reload does to the body of a preview that showed `before`, or `None` while it still
/// loaded, and that shows `now` after it, with a Markdown file in `form`.
#[must_use]
pub(crate) fn reload(before: Option<&Preview>, now: &Preview, form: MarkdownForm) -> BodyChange {
    // The path of a changed image is the same, so this comes before the comparison.
    if let Some(path) = before.and_then(Preview::image_path) {
        return BodyChange::Image(path.to_path_buf());
    }
    if before == Some(now) {
        return BodyChange::Nothing;
    }
    let same_editor = match now {
        Preview::Text { .. } => matches!(before, Some(Preview::Text { .. })),
        Preview::Markdown { .. } => {
            form == MarkdownForm::Source && matches!(before, Some(Preview::Markdown { .. }))
        }
        Preview::Image(_) | Preview::Diff(_) | Preview::Message(_) => false,
    };
    if same_editor {
        BodyChange::Text
    } else {
        BodyChange::View
    }
}

/// The Search row of a preview that shows text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Search {
    /// The Search row is closed.
    Closed,
    /// The Search row is open, and the text highlights its matches.
    Open,
}

/// What Find does in the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Find {
    /// The preview shows no text to search, as for a diff and an image.
    Nothing,
    /// The Search row opens.
    OpenRow,
    /// The Markdown file shows as source first, and then the Search row opens.
    OpenRowOnSource,
    /// The open Search row selects its query, so typing replaces it.
    SelectQuery,
}

/// What Find does in a preview that shows a Markdown file in `form`, or no Markdown file, with
/// the Search row `search` of its text, or `None` without text (`docs/design.md`, Sidebar and
/// Rendered Markdown).
#[must_use]
pub(crate) fn find(form: Option<MarkdownForm>, search: Option<Search>) -> Find {
    match (form, search) {
        (Some(MarkdownForm::Rendered), _) => Find::OpenRowOnSource,
        (_, None) => Find::Nothing,
        (_, Some(Search::Closed)) => Find::OpenRow,
        (_, Some(Search::Open)) => Find::SelectQuery,
    }
}

/// What Esc closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Close {
    SearchRow,
    Preview,
}

/// What Esc closes in a preview with the Search row `search` of its text, or `None` without
/// text. The row's field closes the row on Esc itself, but the text passes Esc on, so with the
/// keyboard in the text the preview's Esc closes the row first (`docs/design.md`, Sidebar).
#[must_use]
pub(crate) fn close(search: Option<Search>) -> Close {
    match search {
        Some(Search::Open) => Close::SearchRow,
        Some(Search::Closed) | None => Close::Preview,
    }
}

/// The row of `text`, counted from 0, that the preview marks when it opens at `line`, counted
/// from 1. A line past the end marks the last line (`docs/design.md`, Mouse), and the empty
/// text after a final line break is no line of the file.
#[must_use]
pub(crate) fn marked_row(text: &str, line: u32) -> usize {
    let last = text.lines().count().saturating_sub(1);
    (line.saturating_sub(1) as usize).min(last)
}

/// How far down the body the marked row sits, as a share of the body's height. Jan picked it
/// in the prototype of the preview opened at a line (`docs/design.md`, Look).
const MARKED_ROW_PLACE: f32 = 1. / 3.;

/// The editor's scroll offset, zero or less, that puts a row whose top lies `row_top` pixels
/// down the text `MARKED_ROW_PLACE` of the way down a body `body_height` pixels high. A row
/// near the top leaves the text at its top.
#[must_use]
pub(crate) fn marked_row_scroll(row_top: f32, body_height: f32) -> f32 {
    -(row_top - body_height * MARKED_ROW_PLACE).max(0.)
}

/// How the preview shows a diff. The last choice belongs to the app, the state file keeps it,
/// and every diff opens in it (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DiffForm {
    #[default]
    Unified,
    SideBySide,
}

impl DiffForm {
    /// The form that the switch between side by side and unified shows next.
    #[must_use]
    pub(crate) fn switched(self) -> DiffForm {
        match self {
            DiffForm::Unified => DiffForm::SideBySide,
            DiffForm::SideBySide => DiffForm::Unified,
        }
    }
}

/// Where the preview shows: as a sheet over the window, or as a panel beside the grid at the window's
/// right. The last move belongs to the app, the state file keeps it, and every preview opens in
/// it (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    #[default]
    Over,
    Beside,
}

impl Place {
    /// The place that the button in the header moves the preview to.
    #[must_use]
    pub(crate) fn moved(self) -> Place {
        match self {
            Place::Over => Place::Beside,
            Place::Beside => Place::Over,
        }
    }

    /// Whether a preview that showed in this place goes over the window when it shows in `now`,
    /// as when a resize, the font size or the sidebar takes the room beside the grid. The
    /// keyboard then leaves the terminals that the preview covers.
    pub(crate) fn goes_over(self, now: Place) -> bool {
        (self, now) == (Place::Beside, Place::Over)
    }
}

/// The room in a window for the panel beside the grid, in pixels at the font size. A drag of
/// its left edge sets its width in whole characters (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PanelRoom {
    /// The width that the terminals span without the panel.
    pub(crate) grid_width: f32,
    /// The space between the terminals and the panel.
    pub(crate) spacing: f32,
    /// The width of one character of the one font.
    pub(crate) character: f32,
    /// The panel's default width, which is also its least.
    pub(crate) default: f32,
}

impl PanelRoom {
    /// Where a preview in `place` shows. Beside the grid it shows only while the grid beside
    /// it would be at least as wide as a panel of the default width, and over the window
    /// otherwise.
    #[must_use]
    pub(crate) fn shown(self, place: Place) -> Place {
        match place {
            Place::Beside if self.widest() >= self.default => Place::Beside,
            Place::Beside | Place::Over => Place::Over,
        }
    }

    /// The panel's width when its saved width is `characters`, or the default with `None`.
    #[must_use]
    pub(crate) fn width(self, characters: Option<u16>) -> f32 {
        self.limits().shown(characters)
    }

    /// The saved width, in whole characters, after a drag that makes the panel `width` pixels
    /// wide.
    #[must_use]
    pub(crate) fn dragged(self, width: f32) -> u16 {
        self.limits().dragged(width)
    }

    fn limits(self) -> Limits {
        Limits {
            character: self.character,
            default: self.default,
            least: self.default,
            most: self.widest(),
        }
    }

    /// The widest panel, which leaves the grid beside it as wide as the panel.
    fn widest(self) -> f32 {
        (self.grid_width - self.spacing) / 2.
    }
}

/// What the switch of segments in the footer switches: a Markdown file or a diff, in the form
/// it shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    Markdown(MarkdownForm),
    Diff(DiffForm),
}

/// A segment of the switch in the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) label: &'static str,
    /// Whether the preview shows this form now. A click on the other segment switches.
    pub(crate) current: bool,
    /// The form that a click on the segment shows.
    pub(crate) form: Switch,
}

impl Switch {
    /// The two segments in order, with the form shown now raised: "Rendered" and "Source" for
    /// Markdown, "Unified" and "Side by side" for a diff (`docs/design.md`, Look).
    pub(crate) fn segments(self) -> [Segment; 2] {
        let segment = |label, form| Segment {
            label,
            current: form == self,
            form,
        };
        match self {
            Switch::Markdown(_) => [
                segment("Rendered", Switch::Markdown(MarkdownForm::Rendered)),
                segment("Source", Switch::Markdown(MarkdownForm::Source)),
            ],
            Switch::Diff(_) => [
                segment("Unified", Switch::Diff(DiffForm::Unified)),
                segment("Side by side", Switch::Diff(DiffForm::SideBySide)),
            ],
        }
    }

    /// The form to show when the preview shows `self` and a segment that shows `clicked` takes
    /// a click: `clicked`, or `None` when it shows already or belongs to the other kind of
    /// switch. The click reads the form shown when it comes, so a footer drawn before the last
    /// switch still shows the clicked form.
    #[must_use]
    pub(crate) fn to(self, clicked: Switch) -> Option<Switch> {
        match (self, clicked) {
            (Switch::Markdown(_), Switch::Markdown(_)) | (Switch::Diff(_), Switch::Diff(_))
                if clicked != self =>
            {
                Some(clicked)
            }
            (Switch::Markdown(_) | Switch::Diff(_), Switch::Markdown(_) | Switch::Diff(_)) => None,
        }
    }
}

/// What the preview's header shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    /// The absolute path of the file, for "copy path" and "open in editor".
    pub(crate) path: PathBuf,
    /// The file's name, without its folder.
    pub(crate) name: String,
    /// The file's folder relative to the root, empty for a file in the root.
    pub(crate) folder: String,
}

impl Header {
    /// The header of `target` in the file tree rooted at `root`.
    pub(crate) fn of(target: &Target, root: &Path) -> Header {
        let path = match target {
            Target::File(path) => path.clone(),
            Target::Change(change) => root.join(&change.path),
        };
        let shown = shown_path(&path, root);
        let name = shown
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let folder = shown
            .parent()
            .unwrap_or(Path::new(""))
            .display()
            .to_string();
        Header { path, name, folder }
    }
}

/// How the footer's buttons, "Copy path" and "Open in editor", show: from the widest form to
/// the narrowest (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FooterFit {
    /// Both with their labels and keys.
    Keys,
    /// Both with their labels and without keys.
    Labels,
    /// "Copy path" with only its icon, and "Open in editor" with its label.
    CopyPathIcon,
}

impl FooterFit {
    /// Every form, the widest first.
    pub(crate) const ALL: [FooterFit; 3] =
        [FooterFit::Keys, FooterFit::Labels, FooterFit::CopyPathIcon];

    /// Whether the buttons show their keys.
    pub(crate) fn shows_keys(self) -> bool {
        match self {
            FooterFit::Keys => true,
            FooterFit::Labels | FooterFit::CopyPathIcon => false,
        }
    }

    /// Whether "Copy path" shows its label.
    pub(crate) fn copy_path_shows_label(self) -> bool {
        match self {
            FooterFit::Keys | FooterFit::Labels => true,
            FooterFit::CopyPathIcon => false,
        }
    }
}

/// The widest form of the footer's buttons whose `width` fits in `room`, or the narrowest when
/// none fits. The buttons drop their keys first, and then "Copy path" its label.
pub(crate) fn footer_fit(room: f32, width: impl Fn(FooterFit) -> f32) -> FooterFit {
    FooterFit::ALL
        .into_iter()
        .find(|fit| width(*fit) <= room)
        .unwrap_or(FooterFit::CopyPathIcon)
}

#[cfg(test)]
mod tests;
