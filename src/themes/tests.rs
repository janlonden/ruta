//! Tests of the built-in themes, the user's theme files and the lookup of a theme by its name.

// A color reads as the six digits of `#rrggbb`, as in the theme files.
#![allow(clippy::unreadable_literal)]

use super::*;
use crate::colors::{mix, rgb};
use crate::look;

#[test]
fn a_built_in_theme_is_found_by_its_name_and_appearance() {
    let dracula = find("Dracula", Appearance::Dark, &[]).unwrap();
    assert_eq!(dracula.terminal_background, rgb(0x282a36));
    let alucard = find("Dracula", Appearance::Light, &[]).unwrap();
    assert_eq!(alucard.terminal_background, rgb(0xfffbeb));
    assert_eq!(find("Ruta", Appearance::Dark, &[]), Some(Theme::dark()));
    assert_eq!(find("Ruta", Appearance::Light, &[]), Some(Theme::light()));
    assert_eq!(find("Dracula Pro", Appearance::Dark, &[]), None);
}

/// A theme with every color black, to find a color that a theme file leaves out.
fn black() -> Theme {
    let black = rgb(0x000000);
    Theme {
        window_background: black,
        unfocused_terminal_background: black,
        terminal_background: black,
        box_background: black,
        foreground: black,
        dim: black,
        accent: black,
        cursor: black,
        ansi: [black; 16],
    }
}

#[test]
fn every_built_in_theme_sets_every_color() {
    for (name, text) in BUILT_IN_FILES {
        let over_ruta = ThemeFile::parse(name, text).unwrap();
        let over_black = ThemeFile::parse_over(name, text, &black(), &black()).unwrap();
        assert_eq!(over_ruta, over_black, "{name} leaves a color out");
    }
}

#[test]
fn every_built_in_name_has_a_theme_for_light_and_for_dark_except_nord() {
    for (name, _) in BUILT_IN_FILES {
        assert!(find(name, Appearance::Dark, &[]).is_some(), "{name}");
        let has_light = find(name, Appearance::Light, &[]).is_some();
        assert_eq!(has_light, name != "Nord", "{name}");
    }
}

#[test]
fn a_theme_file_has_the_tables_it_holds_and_ruta_s_colors_where_it_sets_none() {
    let paper = ThemeFile::parse("paper", "[light]\naccent = \"#b4532a\"\n").unwrap();
    assert_eq!(paper.name, "paper");
    assert_eq!(paper.dark, None);
    let light = paper.light.unwrap();
    assert_eq!(light.accent, rgb(0xb4532a));
    assert_eq!(light.foreground, Theme::light().foreground);
}

#[test]
fn a_bad_color_or_an_unknown_key_in_a_theme_file_is_a_problem_that_names_the_file() {
    assert_eq!(
        ThemeFile::parse("paper", "[dark]\naccent = \"red\"\n"),
        Err(vec![Problem::of_file(
            "themes/paper.toml: dark.accent: red is not a color like #4271ae"
        )])
    );
    let problems = ThemeFile::parse("paper", "[sepia]\naccent = \"#b4532a\"\n").unwrap_err();
    assert!(
        problems[0]
            .text
            .starts_with("themes/paper.toml: line 1: unknown field `sepia`"),
        "{problems:?}"
    );
}

#[test]
fn a_theme_of_the_user_wins_over_the_built_in_theme_of_its_name_and_appearance() {
    let user = [ThemeFile::parse("Nord", "[dark]\naccent = \"#ff0000\"\n[light]\n").unwrap()];
    assert_eq!(
        find("Nord", Appearance::Dark, &user).unwrap().accent,
        rgb(0xff0000)
    );
    assert_eq!(find("Nord", Appearance::Light, &user), Some(Theme::light()));
    let dark_only = [ThemeFile::parse("Dracula", "[dark]\n").unwrap()];
    assert_eq!(
        find("Dracula", Appearance::Light, &dark_only)
            .unwrap()
            .terminal_background,
        rgb(0xfffbeb)
    );
}

#[test]
fn the_names_for_an_appearance_list_the_built_in_themes_and_then_the_user_s_in_order() {
    let user = [
        ThemeFile::parse("paper", "[light]\n").unwrap(),
        ThemeFile::parse("ember", "[dark]\n").unwrap(),
        ThemeFile::parse("Nord", "[light]\n").unwrap(),
    ];
    assert_eq!(
        names(Appearance::Light, &user),
        vec![
            "Ruta",
            "Catppuccin",
            "Dracula",
            "Gruvbox",
            "Rosé Pine",
            "Solarized",
            "Tokyo Night",
            "paper",
            "Nord"
        ]
    );
    assert_eq!(names(Appearance::Dark, &[]).len(), 8);
    assert!(names(Appearance::Dark, &user).contains(&"ember"));
}

/// The contrast ratio of two colors by WCAG 2's formula, from 1 to 21.
fn contrast(one: Rgb, other: Rgb) -> f32 {
    let luminance = |color: Rgb| {
        let channel = |value: u8| {
            let value = f32::from(value) / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    };
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[test]
fn dim_text_in_every_built_in_theme_is_as_readable_as_in_the_others() {
    // The lowest of each ratio among the ten built-in appearances that finding 0507 didn't
    // name, as its ticket measured them: dim text on the focused terminal, on a box and on a
    // selected row of a box, and a selected row against the box. The ticket rounds each to two
    // decimals, so a ratio passes when it rounds to the lowest.
    let (on_terminal, on_box, on_selected_row, selected_row_on_box) = (3.485, 3.245, 2.775, 1.085);
    for appearance in [Appearance::Light, Appearance::Dark] {
        for name in names(appearance, &[]) {
            // Jan kept Dracula's Comment, because the palette has no second gray.
            if (name, appearance) == ("Dracula", Appearance::Dark) {
                continue;
            }
            let theme = find(name, appearance, &[]).unwrap();
            let selected_row = mix(
                theme.foreground,
                theme.box_background,
                look::SELECTION_STRENGTH,
            );
            let at = format!("{name} {}", appearance.name());
            let dim = theme.dim;
            assert!(
                contrast(dim, theme.terminal_background) >= on_terminal,
                "{at}: on the terminal"
            );
            assert!(
                contrast(dim, theme.box_background) >= on_box,
                "{at}: on a box"
            );
            assert!(
                contrast(dim, selected_row) >= on_selected_row,
                "{at}: on a selected row"
            );
            assert!(
                contrast(selected_row, theme.box_background) >= selected_row_on_box,
                "{at}: the selected row against the box"
            );
        }
    }
}
