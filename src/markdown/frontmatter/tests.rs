//! Tests of how Rendered Markdown splits YAML frontmatter into its keys and values.

use super::*;

/// The keys and values of `yaml`.
fn read(yaml: &str) -> Vec<(String, String)> {
    entries(yaml)
        .into_iter()
        .map(|entry| (entry.key, entry.value))
        .collect()
}

/// `pairs` as owned strings.
fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|&(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn a_quoted_value_and_a_list_keep_their_source_text() {
    assert_eq!(
        read("title: \"Ruta: a terminal\"\ntags: [one, two]\nquote: 'it''s'"),
        pairs(&[
            ("title", "\"Ruta: a terminal\""),
            ("tags", "[one, two]"),
            ("quote", "'it''s'"),
        ])
    );
}

#[test]
fn a_value_on_the_lines_under_its_key_loses_only_their_common_indent() {
    assert_eq!(
        read("authors:\n  - Jan\n  - Ann\nconfig:\n  theme: dark\n  font:\n    size: 16\n"),
        pairs(&[
            ("authors", "- Jan\n- Ann"),
            ("config", "theme: dark\nfont:\n  size: 16"),
        ])
    );
}

#[test]
fn a_list_at_the_left_edge_belongs_to_the_key_above_it() {
    assert_eq!(
        read("tags:\n- one\n- two\ntitle: Ruta"),
        pairs(&[("tags", "- one\n- two"), ("title", "Ruta")])
    );
}

#[test]
fn a_block_value_keeps_its_header_and_its_blank_lines_inside() {
    assert_eq!(
        read("notes: |\n  first\n\n  second\n\ntitle: Ruta"),
        pairs(&[("notes", "|\nfirst\n\nsecond"), ("title", "Ruta")])
    );
}

#[test]
fn a_comment_at_the_left_edge_and_a_colon_inside_a_word_start_no_entry() {
    assert_eq!(
        read("# a comment\nurl: https://example.com/a:b\nempty:\n"),
        pairs(&[("url", "https://example.com/a:b"), ("empty", "")])
    );
}

#[test]
fn the_source_of_an_entry_holds_its_lines_without_the_blank_lines_after_it() {
    let sources: Vec<String> = entries("summary: >-\n  Folded\n  text\n\ntitle: Ruta\n")
        .into_iter()
        .map(|entry| entry.source)
        .collect();
    assert_eq!(sources, ["summary: >-\n  Folded\n  text", "title: Ruta"]);
}
