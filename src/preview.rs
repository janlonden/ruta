//! What the preview shows for a file or a change: text, Rendered Markdown, an image, a diff or
//! a message. This
//! module is in the pure core, and `preview/read.rs` in the edge reads the file or runs git.

use std::path::{Path, PathBuf};

use crate::command::Command;
use crate::git;
use crate::markdown::Images;
use crate::sidebar::Target;

mod read;

pub(crate) use read::{found, load};

/// The editor view handles text up to about 50,000 lines, so larger files get a message.
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_LINES: usize = 50_000;

/// The extensions of a file that opens as Rendered Markdown, in lower case (`docs/design.md`,
/// Rendered Markdown). `.mdx` isn't one, as its JSX shows as source.
const MARKDOWN_EXTENSIONS: [&str; 2] = ["md", "markdown"];

/// The extensions that GPUI's `img` element decodes.
const IMAGE_EXTENSIONS: [&str; 22] = [
    "avif", "jpg", "jpeg", "png", "gif", "webp", "tif", "tiff", "tga", "dds", "bmp", "ico", "hdr",
    "exr", "pbm", "pam", "ppm", "pgm", "ff", "farbfeld", "qoi", "svg",
];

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
    Image(Image),
    /// A unified diff from git.
    Diff(String),
    /// Why there is nothing to show.
    Message(String),
}

/// An image file that the preview shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) path: PathBuf,
    /// The image's width in pixels, which GPUI draws as as many logical pixels, or `None` when
    /// the file's header can't be read.
    pub(crate) width: Option<u32>,
}

impl Preview {
    /// The widest the sheet gets for this preview, given `usual`, the widest for a text file,
    /// and `body_padding`, the space at each side of the sheet's body. An image wider than the
    /// usual body widens the sheet to its own width, and every other preview gets the usual
    /// sheet (`docs/design.md`, Look). The grid's width less its margins caps the sheet.
    #[must_use]
    pub(crate) fn sheet_width(&self, usual: f32, body_padding: f32) -> f32 {
        match self {
            Preview::Image(Image {
                width: Some(width), ..
            }) => usual.max(*width as f32 + 2. * body_padding),
            Preview::Image(Image { width: None, .. })
            | Preview::Text { .. }
            | Preview::Markdown { .. }
            | Preview::Diff(_)
            | Preview::Message(_) => usual,
        }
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

/// What the preview shows for a file at `path` that doesn't exist, such as the target of a
/// link in Rendered Markdown (`docs/design.md`, Rendered Markdown).
fn of_missing(path: &Path, root: &Path) -> Preview {
    Preview::Message(format!(
        "The file `{}` doesn't exist.",
        shown_path(path, root).display()
    ))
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

/// How the preview shows a Markdown file. Every file opens rendered (`docs/design.md`, Rendered
/// Markdown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkdownForm {
    Rendered,
    Source,
}

impl MarkdownForm {
    /// The form that the switch between rendered and source shows next.
    #[must_use]
    pub(crate) fn switched(self) -> MarkdownForm {
        match self {
            MarkdownForm::Rendered => MarkdownForm::Source,
            MarkdownForm::Source => MarkdownForm::Rendered,
        }
    }
}

/// What the preview's title row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TitleRow {
    /// The absolute path of the file, for "copy path" and "open in editor".
    pub(crate) path: PathBuf,
    /// The file's name, without its folder.
    pub(crate) name: String,
    /// The file's folder relative to the root, empty for a file in the root.
    pub(crate) folder: String,
}

impl TitleRow {
    /// The title row of `target` in the file tree rooted at `root`.
    pub(crate) fn of(target: &Target, root: &Path) -> TitleRow {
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
        TitleRow { path, name, folder }
    }
}

/// The one action at the right end of the preview's title row. The design names "Close
/// preview" just "Close" there, as the preview is what it closes.
pub(crate) const TITLE_ROW_ACTION: (Command, &str) = (Command::ClosePreview, "Close");

/// The actions of the row under the preview's body in order, with their labels. A Markdown
/// file has the switch between rendered and source, labelled with the form it shows next
/// (`docs/design.md`, Rendered Markdown).
pub(crate) fn row_of_actions(
    markdown: Option<MarkdownForm>,
) -> impl Iterator<Item = (Command, &'static str)> {
    let switch = markdown.map(|form| {
        let label = match form.switched() {
            MarkdownForm::Rendered => "Rendered",
            MarkdownForm::Source => "Source",
        };
        (Command::ToggleMarkdownSource, label)
    });
    [Command::CopyPath, Command::OpenInEditor]
        .map(|command| (command, command.label()))
        .into_iter()
        .chain(switch)
}

#[cfg(test)]
mod tests;
