//! Tests of one setting written into the text of a config file.

use super::*;

fn written(text: &str, key: &str, value: impl Into<Value>) -> String {
    set(Some(text), key, value.into()).unwrap()
}

#[test]
fn a_changed_key_changes_only_its_own_line() {
    let text = "\
# My settings
scrollback = 5000

[font]
# The one I like
family = \"Menlo\" # not SF Mono
size = 13
";
    assert_eq!(
        written(text, "font.family", "Iosevka"),
        "\
# My settings
scrollback = 5000

[font]
# The one I like
family = \"Iosevka\" # not SF Mono
size = 13
"
    );
}

#[test]
fn a_new_key_goes_at_the_end_of_its_table() {
    let text = "\
[font]
family = \"Menlo\" # mine

[keys]
new-terminal = \"cmd-y\"
";
    assert_eq!(
        written(text, "font.size", 14.0),
        "\
[font]
family = \"Menlo\" # mine
size = 14.0

[keys]
new-terminal = \"cmd-y\"
"
    );
}

#[test]
fn a_new_key_outside_any_table_goes_above_the_first_table() {
    let text = "\
editor = \"vim\"

[font]
size = 13
";
    assert_eq!(
        written(text, "scrollback", 20000),
        "\
editor = \"vim\"
scrollback = 20000

[font]
size = 13
"
    );
}

#[test]
fn a_new_table_goes_at_the_end_of_the_file_after_a_blank_line() {
    let text = "\
scrollback = 20000

[font]
size = 13 # big enough
";
    assert_eq!(
        written(text, "theme.dark", "Nord"),
        "\
scrollback = 20000

[font]
size = 13 # big enough

[theme]
dark = \"Nord\"
"
    );
}

#[test]
fn a_missing_file_becomes_the_one_setting() {
    assert_eq!(
        set(None, "theme.light", "Dracula".into()),
        Ok("[theme]\nlight = \"Dracula\"\n".to_string())
    );
    assert_eq!(
        set(None, "theme-mode", "dark".into()),
        Ok("theme-mode = \"dark\"\n".to_string())
    );
}

#[test]
fn a_file_without_a_last_line_break_gets_the_key_on_a_line_of_its_own() {
    assert_eq!(
        written("[font]\nsize = 13", "font.family", "Menlo"),
        "[font]\nsize = 13\nfamily = \"Menlo\"\n"
    );
}

#[test]
fn a_table_written_inline_or_with_dotted_keys_keeps_its_form() {
    assert_eq!(
        written("font = { size = 13 }\n", "font.size", 14.0),
        "font = { size = 14.0 }\n"
    );
    assert_eq!(
        written("font.size = 13\n", "font.family", "Menlo"),
        "font.size = 13\nfont.family = \"Menlo\"\n"
    );
}

#[test]
fn a_file_that_isnt_valid_toml_takes_nothing() {
    assert_eq!(
        set(Some("[font\nsize = 13\n"), "font.size", 14.0.into()),
        Err(Problem::NotToml)
    );
}

#[test]
fn a_key_under_a_value_that_isnt_a_table_takes_nothing() {
    assert_eq!(
        set(Some("font = \"Menlo\"\n"), "font.size", 14.0.into()),
        Err(Problem::NotTable("font".to_string()))
    );
    assert_eq!(
        set(Some("[[font]]\nsize = 13\n"), "font.size", 14.0.into()),
        Err(Problem::NotTable("font".to_string()))
    );
}

#[test]
fn a_table_isnt_replaced_by_a_value() {
    assert_eq!(
        set(Some("[theme]\nlight = \"Nord\"\n"), "theme", "Nord".into()),
        Err(Problem::Table("theme".to_string()))
    );
}

#[test]
fn a_key_of_three_parts_names_a_table_in_a_table() {
    assert_eq!(
        written(
            "[colors.light]\nred = \"#ff0000\"\n",
            "colors.light.blue",
            "#0000ff"
        ),
        "[colors.light]\nred = \"#ff0000\"\nblue = \"#0000ff\"\n"
    );
    assert_eq!(
        set(
            Some("[colors]\nlight = 1\n"),
            "colors.light.blue",
            "#0000ff".into()
        ),
        Err(Problem::NotTable("colors.light".to_string()))
    );
}

#[test]
fn a_new_table_goes_below_the_comments_at_the_end_of_the_file() {
    assert_eq!(
        written("# mine\n", "theme.dark", "Nord"),
        "# mine\n\n[theme]\ndark = \"Nord\"\n"
    );
    assert_eq!(
        written("editor = \"vim\"\n\n# the end\n", "theme.dark", "Nord"),
        "editor = \"vim\"\n\n# the end\n\n[theme]\ndark = \"Nord\"\n"
    );
}
