//! Tests of the lists of "Choose theme", and how typing, the arrow keys and the other
//! appearance's key change them.

use std::collections::BTreeMap;

use super::*;
use crate::command::Platform;
use crate::list::{Key, List, Reply, Scroll};

/// The config in `text` with the user's theme file `paper`, which has a theme for light.
fn config(text: &str) -> Config {
    let paper = BTreeMap::from([(
        "paper".to_string(),
        "[light]\naccent = \"#b4532a\"\n".to_string(),
    )]);
    Config::parse_with_themes(text, &paper, Platform::MacOs).unwrap()
}

fn names(picker: &ThemePicker) -> Vec<&str> {
    picker.matches().iter().map(|entry| &*entry.name).collect()
}

fn selected(picker: &ThemePicker) -> &str {
    &picker.matches()[picker.selected_index()].name
}

#[test]
fn the_list_holds_the_themes_of_the_appearance_with_the_one_in_use_selected() {
    let picker = ThemePicker::new(
        &config("[theme]\nlight = \"Gruvbox\"\n"),
        Appearance::Light,
        Appearance::Light,
    );
    assert_eq!(picker.appearance(), Appearance::Light);
    assert_eq!(
        names(&picker),
        [
            "Ruta",
            "Catppuccin",
            "Dracula",
            "Gruvbox",
            "Rosé Pine",
            "Solarized",
            "Tokyo Night",
            "paper"
        ]
    );
    assert_eq!(selected(&picker), "Gruvbox");
    assert_eq!(picker.on_trial(), (Appearance::Light, "Gruvbox"));

    let dark = ThemePicker::new(&config(""), Appearance::Dark, Appearance::Light);
    assert!(names(&dark).contains(&"Nord"));
    assert!(!names(&dark).contains(&"paper"));
    assert_eq!(selected(&dark), "Ruta");
}

#[test]
fn the_arrow_keys_move_the_selection_and_the_theme_that_shows_and_wrap_around() {
    let picker = ThemePicker::new(&config(""), Appearance::Light, Appearance::Light);
    let (picker, reply) = picker.take(Key::Next);
    assert_eq!(reply, Reply::Changed);
    assert_eq!(picker.on_trial(), (Appearance::Light, "Catppuccin"));
    let (picker, _) = picker.take(Key::Previous);
    let (picker, _) = picker.take(Key::Previous);
    assert_eq!(picker.on_trial(), (Appearance::Light, "paper"));
}

#[test]
fn a_query_keeps_the_names_that_hold_each_word_and_selects_the_first() {
    let picker = ThemePicker::new(&config(""), Appearance::Dark, Appearance::Light).with_query("o");
    assert_eq!(
        names(&picker),
        ["Gruvbox", "Nord", "Rosé Pine", "Solarized", "Tokyo Night"]
    );
    assert_eq!(picker.on_trial(), (Appearance::Dark, "Gruvbox"));
    let picker = picker.with_query("TOKYO n");
    assert_eq!(names(&picker), ["Tokyo Night"]);
}

#[test]
fn with_no_theme_matching_the_theme_in_use_shows_and_enter_keeps_nothing() {
    let picker = ThemePicker::new(
        &config("[theme]\ndark = \"Nord\"\n"),
        Appearance::Light,
        Appearance::Light,
    )
    .with_query("dracula")
    .with_appearance(Appearance::Dark)
    .with_query("z");
    assert_eq!(picker.on_trial(), (Appearance::Dark, "Solarized"));
    let picker = picker.with_query("zz");
    assert_eq!(names(&picker), Vec::<&str>::new());
    assert_eq!(picker.on_trial(), (Appearance::Dark, "Nord"));
    let (picker, reply) = picker.take(Key::Confirm);
    assert_eq!(reply, Reply::Ignored);

    // The list for dark selects the theme in use again, and the list for light keeps Dracula.
    let picker = picker.with_appearance(Appearance::Light);
    assert_eq!(picker.on_trial(), (Appearance::Light, "Dracula"));
    let picker = picker.with_appearance(Appearance::Dark);
    assert_eq!(picker.on_trial(), (Appearance::Dark, "Nord"));
    assert_eq!(
        picker.chosen(),
        Some(vec![(Appearance::Light, "Dracula".to_string())])
    );
}

#[test]
fn the_other_appearance_shows_its_own_list_and_selection_with_an_empty_query() {
    let picker = ThemePicker::new(
        &config("[theme]\ndark = \"Nord\"\n"),
        Appearance::Light,
        Appearance::Light,
    )
    .with_query("sol")
    .with_appearance(Appearance::Dark);
    assert_eq!(picker.appearance(), Appearance::Dark);
    assert_eq!(picker.query(), "");
    assert_eq!(selected(&picker), "Nord");
    assert_eq!(picker.on_trial(), (Appearance::Dark, "Nord"));

    // Each appearance keeps the theme selected in it.
    let picker = picker.with_appearance(Appearance::Light);
    assert_eq!(picker.on_trial(), (Appearance::Light, "Solarized"));
}

#[test]
fn enter_keeps_the_selected_theme_of_each_appearance_that_changed() {
    let picker = ThemePicker::new(&config(""), Appearance::Light, Appearance::Light);
    let (picker, reply) = picker.take(Key::Confirm);
    assert_eq!(reply, Reply::Chosen(Vec::new()));

    let picker = picker
        .with_query("dracula")
        .with_appearance(Appearance::Dark)
        .with_query("nord");
    assert_eq!(
        picker.take(Key::Confirm).1,
        Reply::Chosen(vec![
            (Appearance::Light, "Dracula".to_string()),
            (Appearance::Dark, "Nord".to_string()),
        ])
    );
}

#[test]
fn enter_keeps_the_theme_of_the_appearance_that_the_window_shows_first() {
    let picker = ThemePicker::new(&config(""), Appearance::Light, Appearance::Dark)
        .select(1)
        .with_appearance(Appearance::Dark)
        .select(1);
    assert_eq!(
        picker.chosen(),
        Some(vec![
            (Appearance::Dark, "Catppuccin".to_string()),
            (Appearance::Light, "Catppuccin".to_string()),
        ])
    );
}

#[test]
fn a_row_names_the_users_file_and_the_theme_in_use() {
    let picker = ThemePicker::new(
        &config("[theme]\nlight = \"paper\"\n"),
        Appearance::Light,
        Appearance::Light,
    );
    let notes: Vec<Option<&str>> = picker
        .matches()
        .iter()
        .map(|entry| entry.note.as_deref())
        .collect();
    assert_eq!(notes[0], None);
    assert_eq!(*notes.last().unwrap(), Some("paper.toml · in use"));
    let ruta = ThemePicker::new(&config(""), Appearance::Light, Appearance::Light);
    assert_eq!(ruta.matches()[0].note.as_deref(), Some("in use"));
}

#[test]
fn a_click_selects_the_row_under_the_pointer() {
    let picker = ThemePicker::new(&config(""), Appearance::Light, Appearance::Light).select(2);
    assert_eq!(picker.on_trial(), (Appearance::Light, "Dracula"));
}

#[test]
fn after_enter_the_window_shows_the_kept_theme_of_its_own_appearance() {
    let both = vec![
        (Appearance::Dark, "Nord".to_string()),
        (Appearance::Light, "Dracula".to_string()),
    ];
    assert_eq!(
        shown_after(&both, Appearance::Light),
        Some((Appearance::Light, "Dracula"))
    );
    assert_eq!(
        shown_after(&both, Appearance::Dark),
        Some((Appearance::Dark, "Nord"))
    );
    let dark = vec![(Appearance::Dark, "Nord".to_string())];
    assert_eq!(shown_after(&dark, Appearance::Light), None);
}

#[test]
fn a_box_with_room_for_fewer_rows_shows_the_selected_theme_among_them() {
    let picker = ThemePicker::new(&config(""), Appearance::Light, Appearance::Light).fitting(3);
    assert_eq!(picker.shown(), 0..3);
    let picker = (0..4).fold(picker, |picker, _| picker.select_next());
    assert_eq!(picker.shown(), 2..5);
    let picker = picker.with_query("").with_appearance(Appearance::Dark);
    assert_eq!(picker.shown().len(), 3);
}
