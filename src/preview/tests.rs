//! Tests of what the preview decides to show and its title row.

use std::path::Path;

use crate::command::Command;
use crate::git::{Area, Change};
use crate::sidebar::Target;

use super::*;

/// What the preview shows for the file at `path` that starts with `bytes`, in a folder without
/// files.
fn shown(path: &Path, bytes: &[u8]) -> Preview {
    of_file(path, bytes, |_| false)
}

#[test]
fn a_file_over_2_mb_or_50000_lines_is_too_large_to_show() {
    let too_large = Preview::Message("The file is too large to show.".into());
    let path = Path::new("big.txt");
    let bytes = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    assert_eq!(shown(path, &bytes), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES + 1);
    assert_eq!(shown(path, lines.as_bytes()), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES);
    assert!(matches!(
        shown(path, lines.as_bytes()),
        Preview::Text { .. }
    ));
}

#[test]
fn a_change_without_a_diff_gets_a_message() {
    assert_eq!(
        of_diff(String::new()),
        Preview::Message("Git shows no differences for this file.".into())
    );
}

#[test]
fn the_title_row_names_a_file_and_its_folder_inside_the_root() {
    let target = Target::File("/repo/src/grid/mod.rs".into());
    let title_row = TitleRow::of(&target, Path::new("/repo"));
    assert_eq!(title_row.path, Path::new("/repo/src/grid/mod.rs"));
    assert_eq!(title_row.name, "mod.rs");
    assert_eq!(title_row.folder, "src/grid");
}

#[test]
fn the_title_row_of_a_change_joins_its_path_to_the_root() {
    let change = Change {
        area: Area::Unstaged,
        path: "README.md".into(),
        status: 'M',
        from: None,
        lines: None,
    };
    let title_row = TitleRow::of(&Target::Change(change), Path::new("/repo"));
    assert_eq!(title_row.path, Path::new("/repo/README.md"));
    assert_eq!(title_row.name, "README.md");
    assert_eq!(title_row.folder, "");
}

#[test]
fn a_file_outside_the_root_shows_its_whole_folder() {
    let title_row = TitleRow::of(&Target::File("/notes/today.md".into()), Path::new("/repo"));
    assert_eq!(title_row.folder, "/notes");
}

#[test]
fn a_file_ending_in_md_or_markdown_in_any_case_renders() {
    for name in [
        "README.md",
        "notes.MD",
        "guide.markdown",
        "a/b/Changes.Markdown",
    ] {
        assert_eq!(
            shown(Path::new(name), b"# Title\n"),
            Preview::Markdown {
                text: "# Title\n".into(),
                images: Images::default(),
            },
            "{name}"
        );
    }
}

#[test]
fn mdx_and_a_file_without_an_extension_stay_source() {
    for name in ["page.mdx", "README", "md"] {
        assert!(
            matches!(shown(Path::new(name), b"# Title\n"), Preview::Text { .. }),
            "{name}"
        );
    }
}

#[test]
fn a_markdown_file_over_the_limits_is_too_large_to_show() {
    let too_large = Preview::Message("The file is too large to show.".into());
    let path = Path::new("big.md");
    let bytes = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    assert_eq!(shown(path, &bytes), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES + 1);
    assert_eq!(shown(path, lines.as_bytes()), too_large);
}

#[test]
fn the_switch_turns_rendered_markdown_into_source_and_back() {
    assert_eq!(MarkdownForm::Rendered.switched(), MarkdownForm::Source);
    assert_eq!(MarkdownForm::Source.switched(), MarkdownForm::Rendered);
}

#[test]
fn close_is_alone_in_the_title_row_and_the_others_are_under_the_body() {
    assert_eq!(TITLE_ROW_ACTION, (Command::ClosePreview, "Close"));
    let labels = |markdown| {
        row_of_actions(markdown)
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
    };
    let copy = Command::CopyPath.label();
    let open = Command::OpenInEditor.label();
    assert_eq!(labels(None), [copy, open]);
    assert_eq!(labels(Some(MarkdownForm::Rendered)), [copy, open, "Source"]);
    assert_eq!(labels(Some(MarkdownForm::Source)), [copy, open, "Rendered"]);
    let commands: Vec<Command> = row_of_actions(Some(MarkdownForm::Source))
        .map(|(command, _)| command)
        .collect();
    assert_eq!(
        commands,
        [
            Command::CopyPath,
            Command::OpenInEditor,
            Command::ToggleMarkdownSource
        ]
    );
}

/// The preview of an image that is `width` pixels wide, or whose width can't be read.
fn image(width: Option<u32>) -> Preview {
    Preview::Image(Image {
        path: "shot.png".into(),
        width,
    })
}

#[test]
fn an_image_no_wider_than_the_usual_body_gets_the_usual_sheet() {
    // A sheet of 700 pixels with 12 at each side has a body of 676.
    assert_eq!(image(Some(48)).sheet_width(700., 12.), 700.);
    assert_eq!(image(Some(676)).sheet_width(700., 12.), 700.);
}

#[test]
fn a_wider_image_widens_the_sheet_to_its_width_and_the_bodys_padding() {
    assert_eq!(image(Some(677)).sheet_width(700., 12.), 701.);
    assert_eq!(image(Some(2400)).sheet_width(700., 12.), 2424.);
}

#[test]
fn an_image_whose_width_cant_be_read_gets_the_usual_sheet() {
    assert_eq!(image(None).sheet_width(700., 12.), 700.);
}

#[test]
fn a_text_a_markdown_file_a_diff_and_a_message_get_the_usual_sheet() {
    let long_line = "a".repeat(400);
    let previews = [
        Preview::Text {
            text: long_line.clone(),
            language: "txt".into(),
        },
        shown(Path::new("a.md"), long_line.as_bytes()),
        Preview::Diff(format!("+{long_line}\n")),
        Preview::Message(long_line),
    ];
    for preview in previews {
        assert_eq!(preview.sheet_width(700., 12.), 700., "{preview:?}");
    }
}
