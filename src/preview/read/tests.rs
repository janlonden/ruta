//! These tests read files and diffs from scratch git repos.

use super::*;
use crate::git::{self, Area};
use crate::testing::{self, write, write_bytes};

#[test]
fn a_text_file_is_shown_as_source_with_the_language_of_its_extension() {
    let folder = testing::folder("preview-text");
    write(&folder, "Cargo.toml", "[package]\n");
    assert_eq!(
        load(&Target::File(folder.join("Cargo.toml")), &folder),
        Preview::Text {
            text: "[package]\n".into(),
            language: "toml".into(),
        }
    );
}

#[test]
fn a_file_without_an_extension_takes_its_name_as_the_language() {
    let folder = testing::folder("preview-name");
    write(&folder, "Makefile", "all:\n");
    let preview = load(&Target::File(folder.join("Makefile")), &folder);
    assert!(matches!(preview, Preview::Text { language, .. } if language == "Makefile"));
}

#[test]
fn an_image_file_is_shown_as_an_image() {
    let folder = testing::folder("preview-image");
    write_bytes(&folder, "logo.PNG", b"\x89PNG");
    let path = folder.join("logo.PNG");
    assert_eq!(
        load(&Target::File(path.clone()), &folder),
        Preview::Image(path)
    );
}

#[test]
fn a_binary_or_missing_file_gets_a_message() {
    let folder = testing::folder("preview-binary");
    write_bytes(&folder, "app.bin", b"\x7fELF\0\0\0");
    assert!(matches!(
        load(&Target::File(folder.join("app.bin")), &folder),
        Preview::Message(_)
    ));
    assert!(matches!(
        load(&Target::File(folder.join("gone.txt")), &folder),
        Preview::Message(_)
    ));
}

#[test]
fn a_changed_text_file_shows_its_diff_and_a_changed_image_shows_the_image() {
    let repo = testing::repo("preview-change", &[("a.txt", "a\n")]);
    write(&repo, "a.txt", "a\nb\n");
    write_bytes(&repo, "shot.png", b"\x89PNG\0");
    let changes = git::status(&repo).changes;
    assert_eq!(changes[0].area, Area::Unstaged);
    match load(&Target::Change(changes[0].clone()), &repo) {
        Preview::Diff(text) => assert!(text.contains("+b\n"), "{text}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        load(&Target::Change(changes[1].clone()), &repo),
        Preview::Image(repo.join("shot.png"))
    );
}

#[test]
fn a_changed_markdown_file_shows_its_diff_and_not_rendered_markdown() {
    let repo = testing::repo("preview-markdown-change", &[("README.md", "# A\n")]);
    write(&repo, "README.md", "# A\n\nB\n");
    let changes = git::status(&repo).changes;
    match load(&Target::Change(changes[0].clone()), &repo) {
        Preview::Diff(text) => assert!(text.contains("+B\n"), "{text}"),
        other => panic!("{other:?}"),
    }
}
