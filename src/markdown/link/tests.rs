//! Tests of where a link in Rendered Markdown leads.

use std::path::{Path, PathBuf};

use super::*;

/// The Markdown file that holds the links of these tests.
const FILE: &str = "/repo/docs/guide.md";

/// Where `link` in `FILE` leads, in a tree where `files` are files and `folders` are folders.
fn resolved(link: &str, files: &[&str], folders: &[&str]) -> Link {
    resolve(link, Path::new(FILE), |path| {
        let is = |paths: &[&str]| paths.iter().any(|known| Path::new(known) == path);
        if is(files) {
            Found::File
        } else if is(folders) {
            Found::Folder
        } else {
            Found::Nothing
        }
    })
}

#[test]
fn a_relative_link_resolves_against_the_markdown_files_folder() {
    assert_eq!(
        resolved("other.md", &["/repo/docs/other.md"], &[]),
        Link::File(PathBuf::from("/repo/docs/other.md"))
    );
}

#[test]
fn dot_dot_and_a_dot_prefix_resolve_to_the_path_without_them() {
    assert_eq!(
        resolved("../README.md", &["/repo/README.md"], &[]),
        Link::File(PathBuf::from("/repo/README.md"))
    );
    assert_eq!(
        resolved("./other.md", &["/repo/docs/other.md"], &[]),
        Link::File(PathBuf::from("/repo/docs/other.md"))
    );
    assert_eq!(
        resolved("./a/../../src/./main.rs", &["/repo/src/main.rs"], &[]),
        Link::File(PathBuf::from("/repo/src/main.rs"))
    );
}

#[test]
fn a_link_to_a_folder_or_to_nothing_says_so() {
    assert_eq!(
        resolved("../src", &[], &["/repo/src"]),
        Link::Folder(PathBuf::from("/repo/src"))
    );
    assert_eq!(
        resolved("../src/", &[], &["/repo/src"]),
        Link::Folder(PathBuf::from("/repo/src"))
    );
    assert_eq!(
        resolved("gone.md", &[], &[]),
        Link::Missing(PathBuf::from("/repo/docs/gone.md"))
    );
}

#[test]
fn an_anchor_after_the_path_leaves_the_file() {
    assert_eq!(
        resolved("other.md#part", &["/repo/docs/other.md"], &[]),
        Link::File(PathBuf::from("/repo/docs/other.md"))
    );
}

#[test]
fn a_url_encoded_character_is_decoded() {
    assert_eq!(
        resolved("my%20notes.md", &["/repo/docs/my notes.md"], &[]),
        Link::File(PathBuf::from("/repo/docs/my notes.md"))
    );
    assert_eq!(
        resolved("caf%C3%A9.md", &["/repo/docs/café.md"], &[]),
        Link::File(PathBuf::from("/repo/docs/café.md"))
    );
}

#[test]
fn a_percent_sign_without_two_hex_digits_stays_as_written() {
    for (written, file) in [
        ("100%.md", "/repo/docs/100%.md"),
        ("a%2.md", "/repo/docs/a%2.md"),
        ("a%+1.md", "/repo/docs/a%+1.md"),
        ("%%41.md", "/repo/docs/%A.md"),
    ] {
        assert_eq!(
            resolved(written, &[file], &[]),
            Link::File(PathBuf::from(file)),
            "{written}"
        );
    }
}

#[test]
fn an_absolute_path_is_kept() {
    assert_eq!(
        resolved("/etc/hosts", &["/etc/hosts"], &[]),
        Link::File(PathBuf::from("/etc/hosts"))
    );
}

#[test]
fn http_and_https_in_any_case_are_web_urls() {
    for url in [
        "http://example.com",
        "https://example.com/a%20b?q=1#top",
        "HTTPS://EXAMPLE.COM",
    ] {
        assert_eq!(resolved(url, &[], &[]), Link::Web(url.to_string()));
    }
}

#[test]
fn a_url_without_its_scheme_is_a_web_url_over_https() {
    assert_eq!(
        resolved("//example.com/a", &[], &[]),
        Link::Web("https://example.com/a".into())
    );
}

#[test]
fn another_scheme_goes_to_the_system_as_written() {
    for url in [
        "mailto:jan@example.com",
        "ftp://example.com",
        "x-man-page://ls",
        "file:///etc/hosts",
    ] {
        assert_eq!(resolved(url, &[], &[]), Link::Other(url.to_string()));
    }
}

#[test]
fn a_hash_link_is_an_anchor_in_the_same_file() {
    assert_eq!(
        resolved("#getting-started", &[], &[]),
        Link::Anchor("getting-started".into())
    );
    assert_eq!(
        resolved("#caf%C3%A9", &[], &[]),
        Link::Anchor("café".into())
    );
}

/// A Windows file name can't hold `:`, so there such a link leads to no file, and only the
/// scheme is checked: the link is a path and not a URL.
#[test]
fn a_colon_after_a_slash_or_a_dot_is_part_of_a_path() {
    for (link, file) in [
        ("./a:b.md", "/repo/docs/a:b.md"),
        ("notes/a:b.md", "/repo/docs/notes/a:b.md"),
    ] {
        let resolved = resolved(link, &[file], &[]);
        if cfg!(windows) {
            assert!(matches!(resolved, Link::Missing(_)), "{resolved:?}");
        } else {
            assert_eq!(resolved, Link::File(PathBuf::from(file)));
        }
    }
}

/// The source text of the heading that `anchor` finds in `source`.
fn heading_of<'a>(source: &'a str, anchor: &str) -> Option<&'a str> {
    heading(source, anchor).map(|range| &source[range])
}

#[test]
fn an_anchor_finds_the_heading_with_its_text_in_lower_case_and_hyphens_for_spaces() {
    let source = "# Ruta\n\nText.\n\n## Getting started\n\nMore.\n";
    assert_eq!(
        heading_of(source, "getting-started"),
        Some("## Getting started")
    );
    assert_eq!(heading_of(source, "ruta"), Some("# Ruta"));
    assert_eq!(
        heading_of(source, "Getting-Started"),
        Some("## Getting started")
    );
    assert_eq!(heading_of(source, "nothing"), None);
}

#[test]
fn an_anchor_leaves_out_punctuation_and_markup_but_keeps_hyphens_and_underscores() {
    let source = "## What's new?\n\n### The `ruta_config` [file](a.md) **here**\n\n## A - B\n";
    assert_eq!(heading_of(source, "whats-new"), Some("## What's new?"));
    assert_eq!(
        heading_of(source, "the-ruta_config-file-here"),
        Some("### The `ruta_config` [file](a.md) **here**")
    );
    assert_eq!(heading_of(source, "a---b"), Some("## A - B"));
}

#[test]
fn a_repeated_heading_gets_a_number_after_its_anchor() {
    let source = "## Notes\n\none\n\n## Notes\n\ntwo\n\n## Notes\n";
    let first = heading(source, "notes").unwrap();
    let second = heading(source, "notes-1").unwrap();
    let third = heading(source, "notes-2").unwrap();
    assert!(first.start < second.start && second.start < third.start);
    assert_eq!(&source[third], "## Notes");
}

#[test]
fn a_setext_heading_counts_and_a_hash_in_code_or_frontmatter_does_not() {
    let source = "---\ntitle: Notes\n---\n\n```sh\n# notes\n```\n\nNotes\n-----\n";
    assert_eq!(heading_of(source, "notes"), Some("Notes\n-----"));
    assert_eq!(heading_of(source, "title-notes"), None);
}
