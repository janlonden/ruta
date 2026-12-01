//! Tests of which image in Rendered Markdown shows a file and which shows its alt text.

use std::path::{Path, PathBuf};

use std::sync::Arc;

use super::*;

const FOLDER: &str = "/repo/docs";

/// What the image at `url` shows, with every path a file.
fn found(url: &str) -> Image {
    image(url, Path::new(FOLDER), |_| true)
}

#[test]
fn a_relative_path_shows_the_file_in_the_markdown_files_folder() {
    assert_eq!(
        found("img/shot.png"),
        Image::File(PathBuf::from("/repo/docs/img/shot.png"))
    );
    assert_eq!(
        found("../logo.svg"),
        Image::File(PathBuf::from("/repo/logo.svg"))
    );
}

#[test]
fn an_image_path_resolves_as_a_link_path_does() {
    assert_eq!(
        found("my%20pic.png"),
        Image::File(PathBuf::from("/repo/docs/my pic.png"))
    );
    assert_eq!(
        found("./img/../shot.png#part"),
        Image::File(PathBuf::from("/repo/docs/shot.png"))
    );
}

#[test]
fn an_absolute_path_shows_that_file() {
    assert_eq!(
        found("/srv/pictures/a.png"),
        Image::File(PathBuf::from("/srv/pictures/a.png"))
    );
}

#[test]
fn a_url_with_any_scheme_is_remote() {
    for url in [
        "https://example.com/a.png",
        "http://example.com/a.png",
        "HTTPS://example.com/a.png",
        "ftp://example.com/a.png",
        "file:///repo/a.png",
        "data:image/png;base64,AAAA",
        "//example.com/a.png",
    ] {
        assert_eq!(found(url), Image::Remote, "{url}");
    }
}

#[test]
fn a_local_path_that_is_not_a_file_is_missing() {
    let shown = image("gone.png", Path::new(FOLDER), |path| {
        path != Path::new("/repo/docs/gone.png")
    });
    assert_eq!(shown, Image::Missing);
}

#[test]
fn a_remote_image_is_never_checked_on_disk() {
    let shown = image("https://example.com/a.png", Path::new(FOLDER), |path| {
        panic!("checked {path:?}")
    });
    assert_eq!(shown, Image::Remote);
}

/// The images of `source` in `FOLDER`, where only `files` are files.
fn images_of(source: &str, files: &[&str]) -> Images {
    Images::of(source, Path::new(FOLDER), |path| {
        files.iter().any(|file| Path::new(file) == path)
    })
}

#[test]
fn the_images_of_a_file_show_the_local_files_that_exist() {
    let images = images_of(
        "# Shots\n\n![a](img/a.png) and ![gone](gone.png)\n\n\
         - ![b](../b%20c.png)\n",
        &["/repo/docs/img/a.png", "/repo/b c.png"],
    );
    assert_eq!(
        images.file("img/a.png").map(Arc::as_ref),
        Some(Path::new("/repo/docs/img/a.png"))
    );
    assert_eq!(
        images.file("../b%20c.png").map(Arc::as_ref),
        Some(Path::new("/repo/b c.png"))
    );
    assert_eq!(images.file("gone.png").map(Arc::as_ref), None);
    assert_eq!(images.file("other.png").map(Arc::as_ref), None);
}

#[test]
fn the_images_of_a_file_check_no_remote_image_on_disk() {
    let images = Images::of(
        "![badge](https://example.com/a.png) ![x](//example.com/b.png)\n",
        Path::new(FOLDER),
        |path| panic!("checked {path:?}"),
    );
    assert_eq!(
        images.file("https://example.com/a.png").map(Arc::as_ref),
        None
    );
}

#[test]
fn a_reference_style_image_shows_the_file_of_its_definition() {
    let images = images_of(
        "![Logo][logo] ![Badge][badge]\n\n\
         [logo]: img/logo.png\n\
         [Logo]: img/second.png\n\
         [badge]: https://example.com/badge.png\n",
        &["/repo/docs/img/logo.png", "/repo/docs/img/second.png"],
    );
    assert_eq!(
        images.file("img/logo.png").map(Arc::as_ref),
        Some(Path::new("/repo/docs/img/logo.png"))
    );
    // CommonMark uses the first definition of a name.
    assert_eq!(images.file("img/second.png").map(Arc::as_ref), None);
    assert_eq!(images.definition("logo"), Some("img/logo.png"));
    assert_eq!(
        images.definition("badge"),
        Some("https://example.com/badge.png")
    );
    assert_eq!(images.definition("other"), None);
}
