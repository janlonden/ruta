//! These tests read files and diffs from scratch git repos.

use std::sync::Arc;

use super::*;
use crate::git::{self, Area};
use crate::markdown::link::Found;
use crate::testing::{self, write, write_bytes};

#[test]
fn a_text_file_is_shown_as_source_with_the_language_of_its_extension() {
    let folder = testing::folder("preview-text");
    write(&folder, "Cargo.toml", "[package]\n");
    assert_eq!(
        load(
            &Target::File(folder.join("Cargo.toml")),
            &folder,
            Load::Open
        ),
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
    let preview = load(&Target::File(folder.join("Makefile")), &folder, Load::Open);
    assert!(matches!(preview, Preview::Text { language, .. } if language == "Makefile"));
}

#[test]
fn an_image_file_is_shown_as_an_image() {
    let folder = testing::folder("preview-image");
    write_bytes(&folder, "logo.PNG", b"\x89PNG");
    let path = folder.join("logo.PNG");
    assert_eq!(
        load(&Target::File(path.clone()), &folder, Load::Open),
        Preview::Image(path)
    );
}

#[test]
fn an_avif_or_tga_file_opens_as_a_file_that_isnt_an_image() {
    let folder = testing::folder("preview-undecodable-image");
    let bytes = b"\0\0\0\x1cftypavif\0\0\0\0";
    write_bytes(&folder, "other.bin", bytes);
    let other = load(&Target::File(folder.join("other.bin")), &folder, Load::Open);
    assert!(matches!(other, Preview::Message(_)), "{other:?}");
    for name in ["photo.avif", "sprite.TGA"] {
        write_bytes(&folder, name, bytes);
        assert_eq!(
            load(&Target::File(folder.join(name)), &folder, Load::Open),
            other,
            "{name}"
        );
    }
}

#[test]
fn a_markdown_file_comes_with_the_local_images_that_exist() {
    let folder = testing::folder("preview-markdown-images");
    write(
        &folder,
        "docs/a.md",
        "![shot](img/shot.png) ![gone](gone.png) ![badge](https://example.com/b.png)\n",
    );
    write_bytes(&folder, "docs/img/shot.png", b"\x89PNG");
    let Preview::Markdown { images, .. } =
        load(&Target::File(folder.join("docs/a.md")), &folder, Load::Open)
    else {
        panic!("not Rendered Markdown");
    };
    assert_eq!(
        images.file("img/shot.png").map(Arc::as_ref),
        Some(folder.join("docs/img/shot.png").as_path())
    );
    assert_eq!(images.file("gone.png").map(Arc::as_ref), None);
}

#[test]
fn a_binary_file_gets_a_message() {
    let folder = testing::folder("preview-binary");
    write_bytes(&folder, "app.bin", b"\x7fELF\0\0\0");
    assert!(matches!(
        load(&Target::File(folder.join("app.bin")), &folder, Load::Open),
        Preview::Message(_)
    ));
}

#[test]
fn a_missing_file_gets_a_message_with_its_path_from_the_root() {
    let folder = testing::folder("preview-missing");
    let separator = crate::command::Platform::current().separator();
    assert_eq!(
        load(
            &Target::File(folder.join("docs").join("gone.md")),
            &folder,
            Load::Open
        ),
        Preview::Message(format!("The file `docs{separator}gone.md` doesn't exist."))
    );
    let outside = testing::folder("preview-missing-outside").join("gone.md");
    assert_eq!(
        load(&Target::File(outside.clone()), &folder, Load::Open),
        Preview::Message(format!("The file `{}` doesn't exist.", outside.display()))
    );
}

#[test]
fn a_file_that_is_gone_when_the_preview_reloads_it_was_deleted() {
    let folder = testing::folder("preview-deleted");
    assert_eq!(
        load(&Target::File(folder.join("gone.md")), &folder, Load::Reload),
        Preview::Message("The file was deleted.".into())
    );
}

#[test]
fn a_missing_image_gets_the_message_of_a_missing_or_deleted_file() {
    let folder = testing::folder("preview-missing-image");
    let path = folder.join("gone.png");
    assert_eq!(
        load(&Target::File(path.clone()), &folder, Load::Open),
        Preview::Message("The file `gone.png` doesn't exist.".into())
    );
    assert_eq!(
        load(&Target::File(path), &folder, Load::Reload),
        Preview::Message("The file was deleted.".into())
    );
}

#[test]
fn found_tells_a_file_from_a_folder_and_from_nothing() {
    let folder = testing::folder("preview-found");
    write(&folder, "docs/a.md", "# A\n");
    assert_eq!(found(&folder.join("docs/a.md")), Found::File);
    assert_eq!(found(&folder.join("docs")), Found::Folder);
    assert_eq!(found(&folder.join("gone")), Found::Nothing);
}

#[test]
fn a_changed_text_file_shows_its_diff_and_a_changed_image_shows_the_image() {
    let repo = testing::repo("preview-change", &[("a.txt", "a\n")]);
    write(&repo, "a.txt", "a\nb\n");
    write_bytes(&repo, "shot.png", b"\x89PNG\0");
    let changes = git::status(&repo).changes;
    assert_eq!(changes[0].area, Area::Unstaged);
    let preview = load(&Target::Change(changes[0].clone()), &repo, Load::Open);
    let Preview::Diff(text) = &preview else {
        panic!("{preview:?}")
    };
    assert!(text.contains("+b\n"), "{text}");
    assert_eq!(
        load(&Target::Change(changes[1].clone()), &repo, Load::Open),
        Preview::Image(repo.join("shot.png"))
    );
}

#[test]
fn a_changed_markdown_file_shows_its_diff_and_not_rendered_markdown() {
    let repo = testing::repo("preview-markdown-change", &[("README.md", "# A\n")]);
    write(&repo, "README.md", "# A\n\nB\n");
    let changes = git::status(&repo).changes;
    let preview = load(&Target::Change(changes[0].clone()), &repo, Load::Open);
    let Preview::Diff(text) = &preview else {
        panic!("{preview:?}")
    };
    assert!(text.contains("+B\n"), "{text}");
}
