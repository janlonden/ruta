//! Tests of which image in Rendered Markdown shows a file and which shows its alt text.

use std::path::{Path, PathBuf};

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
