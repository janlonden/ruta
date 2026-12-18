//! Tests of how the color of a character cell resolves to RGB.

// A color reads as the six digits of `#rrggbb`, as in the themes of `colors.rs`.
#![allow(clippy::unreadable_literal)]

use super::*;

fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

#[test]
fn the_color_cube_follows_xterm() {
    let colors = Colors::default();
    let theme = Theme::dark();
    assert_eq!(theme.resolve(Color::Indexed(16), &colors), rgb(0x000000));
    assert_eq!(theme.resolve(Color::Indexed(196), &colors), rgb(0xff0000));
    assert_eq!(theme.resolve(Color::Indexed(231), &colors), rgb(0xffffff));
    assert_eq!(theme.resolve(Color::Indexed(110), &colors), rgb(0x87afd7));
}

#[test]
fn the_gray_ramp_follows_xterm() {
    let colors = Colors::default();
    let theme = Theme::light();
    assert_eq!(theme.resolve(Color::Indexed(232), &colors), rgb(0x080808));
    assert_eq!(theme.resolve(Color::Indexed(255), &colors), rgb(0xeeeeee));
}

#[test]
fn a_true_color_passes_through() {
    let colors = Colors::default();
    let color = Color::Spec(rgb(0x123456));
    assert_eq!(Theme::dark().resolve(color, &colors), rgb(0x123456));
}

#[test]
fn the_named_colors_come_from_the_theme() {
    let colors = Colors::default();
    for theme in [Theme::dark(), Theme::light()] {
        let foreground = Color::Named(NamedColor::Foreground);
        let background = Color::Named(NamedColor::Background);
        let red = Color::Named(NamedColor::Red);
        assert_eq!(theme.resolve(foreground, &colors), theme.foreground);
        assert_eq!(
            theme.resolve(background, &colors),
            theme.terminal_background
        );
        assert_eq!(theme.resolve(red, &colors), theme.ansi[1]);
        assert_eq!(theme.resolve(Color::Indexed(9), &colors), theme.ansi[9]);
    }
}

#[test]
fn light_and_dark_have_their_own_backgrounds() {
    let (light, dark) = (Theme::light(), Theme::dark());
    assert_ne!(light.terminal_background, dark.terminal_background);
    // A light background is brighter than its text, and a dark one darker.
    assert!(light.terminal_background.r > light.foreground.r);
    assert!(dark.terminal_background.r < dark.foreground.r);
}

#[test]
fn only_the_focused_terminal_has_the_brightest_background_of_the_terminals() {
    let theme = Theme::dark();
    assert_eq!(theme.terminal(true), rgb(0x232325));
    assert_eq!(theme.terminal(false), rgb(0x1b1b1d));
}

#[test]
fn the_backgrounds_get_brighter_from_the_window_to_the_boxes_over_the_grid() {
    for theme in [Theme::light(), Theme::dark()] {
        assert!(theme.window_background.r < theme.unfocused_terminal_background.r);
        assert!(theme.unfocused_terminal_background.r < theme.terminal_background.r);
        assert!(theme.terminal_background.r <= theme.box_background.r);
    }
    // Only in dark mode a box has a gray of its own.
    let (light, dark) = (Theme::light(), Theme::dark());
    assert_eq!(light.box_background, light.terminal_background);
    assert_ne!(dark.box_background, dark.terminal_background);
}

#[test]
fn a_color_a_program_set_wins_over_the_theme() {
    let mut colors = Colors::default();
    colors[NamedColor::Foreground] = Some(rgb(0x010203));
    colors[3] = Some(rgb(0x040506));
    let theme = Theme::dark();
    let foreground = Color::Named(NamedColor::Foreground);
    assert_eq!(theme.resolve(foreground, &colors), rgb(0x010203));
    assert_eq!(theme.resolve(Color::Indexed(3), &colors), rgb(0x040506));
}

#[test]
fn a_color_query_answers_the_palette_and_the_special_colors() {
    let colors = Colors::default();
    let theme = Theme::dark();
    assert_eq!(theme.for_index(1, &colors), theme.ansi[1]);
    assert_eq!(theme.for_index(256, &colors), theme.foreground);
    assert_eq!(theme.for_index(257, &colors), theme.terminal_background);
    assert_eq!(theme.for_index(258, &colors), theme.cursor);
}

#[test]
fn dim_colors_are_darker() {
    let colors = Colors::default();
    let theme = Theme::dark();
    let dim = theme.resolve(Color::Named(NamedColor::DimRed), &colors);
    assert!(dim.r < theme.ansi[1].r);
}

#[test]
fn mixing_moves_a_color_toward_another() {
    assert_eq!(mix(rgb(0xffffff), rgb(0x000000), 0.), rgb(0x000000));
    assert_eq!(mix(rgb(0xffffff), rgb(0x000000), 1.), rgb(0xffffff));
    assert_eq!(mix(rgb(0xc86400), rgb(0x000000), 0.5), rgb(0x643200));
}

/// A character cell with gray text on black and `flags`.
fn gray_on_black(flags: Flags) -> Cell {
    Cell {
        fg: Color::Spec(rgb(0x969696)),
        bg: Color::Spec(rgb(0x000000)),
        flags,
        ..Cell::default()
    }
}

/// The colors of `cell` in the dark theme with an orange accent, mixed in at one half when
/// `highlight` is `Selected`.
fn colors_of(cell: &Cell, highlight: Highlight) -> CharacterCellColors {
    let theme = Theme {
        accent: rgb(0xc86400),
        ..Theme::dark()
    };
    theme.character_cell_colors(cell, &Colors::default(), highlight, 0.5)
}

#[test]
fn a_plain_character_cell_has_its_own_text_and_background() {
    assert_eq!(
        colors_of(&gray_on_black(Flags::empty()), Highlight::None),
        CharacterCellColors {
            text: rgb(0x969696),
            background: rgb(0x000000)
        }
    );
}

#[test]
fn an_inverse_character_cell_swaps_its_text_and_background() {
    assert_eq!(
        colors_of(&gray_on_black(Flags::INVERSE), Highlight::None),
        CharacterCellColors {
            text: rgb(0x000000),
            background: rgb(0x969696)
        }
    );
}

#[test]
fn a_dim_character_cell_has_text_at_two_thirds_of_its_strength() {
    assert_eq!(
        colors_of(&gray_on_black(Flags::DIM), Highlight::None).text,
        rgb(0x636363)
    );
}

#[test]
fn hidden_text_takes_the_color_of_the_background_it_ends_up_on() {
    let hidden = colors_of(&gray_on_black(Flags::HIDDEN), Highlight::None);
    assert_eq!(hidden.text, rgb(0x000000));
    let inverse = colors_of(
        &gray_on_black(Flags::HIDDEN | Flags::INVERSE),
        Highlight::None,
    );
    assert_eq!(inverse.text, rgb(0x969696));
    assert_eq!(inverse.background, rgb(0x969696));
}

#[test]
fn a_selected_character_cell_mixes_the_accent_into_its_background_and_keeps_its_text() {
    assert_eq!(
        colors_of(&gray_on_black(Flags::empty()), Highlight::Selected),
        CharacterCellColors {
            text: rgb(0x969696),
            background: rgb(0x643200)
        }
    );
}

#[test]
fn the_current_match_of_a_search_is_drawn_on_yellow_in_the_terminal_background() {
    let theme = Theme::dark();
    let cell = gray_on_black(Flags::INVERSE);
    assert_eq!(
        theme.character_cell_colors(&cell, &Colors::default(), Highlight::CurrentMatch, 0.5),
        CharacterCellColors {
            text: rgb(0x232325),
            background: rgb(0xffd60a)
        }
    );
}

#[test]
fn another_match_of_a_search_mixes_yellow_into_its_background_and_keeps_its_text() {
    let theme = Theme::dark();
    let cell = gray_on_black(Flags::empty());
    assert_eq!(
        theme.character_cell_colors(&cell, &Colors::default(), Highlight::Match, 0.5),
        CharacterCellColors {
            text: rgb(0x969696),
            background: rgb(0x806b05)
        }
    );
}

#[test]
fn the_current_match_wins_over_the_selection_and_the_selection_over_other_matches() {
    assert_eq!(
        Highlight::new(Some(InMatch::Current), true),
        Highlight::CurrentMatch
    );
    assert_eq!(
        Highlight::new(Some(InMatch::Other), true),
        Highlight::Selected
    );
    assert_eq!(
        Highlight::new(Some(InMatch::Other), false),
        Highlight::Match
    );
    assert_eq!(Highlight::new(None, false), Highlight::None);
}

#[test]
fn dim_text_has_the_dim_color_and_other_text_the_foreground() {
    let theme = Theme {
        foreground: rgb(0xeeeeee),
        dim: rgb(0x777777),
        ..Theme::dark()
    };
    assert_eq!(theme.text(true), rgb(0x777777));
    assert_eq!(theme.text(false), rgb(0xeeeeee));
}

#[test]
fn the_text_on_the_accent_is_white_in_light_mode_and_the_windows_background_in_dark_mode() {
    let light = Theme::light();
    assert_eq!(light.on_accent(), rgb(0xffffff));
    let dark = Theme::dark();
    assert_eq!(dark.on_accent(), dark.window_background);
}

/// A dark theme with a dark accent, where white reads on the accent and the window's dark
/// background doesn't, and a light theme with a pale accent, where the window's gray reads
/// better than white (`docs/design.md`, Look).
#[test]
fn the_text_on_the_accent_is_white_or_the_windows_background_whichever_has_more_contrast() {
    let dark = Theme {
        accent: rgb(0x0a3069),
        ..Theme::dark()
    };
    assert_eq!(dark.on_accent(), rgb(0xffffff));
    let light = Theme {
        window_background: rgb(0x9a9a9a),
        accent: rgb(0xffffaa),
        ..Theme::light()
    };
    assert_eq!(light.on_accent(), rgb(0x9a9a9a));
}

#[test]
fn the_brighter_of_the_box_and_the_text_draws_a_switchs_knob() {
    let light = Theme::light();
    assert_eq!(light.brightest(), light.box_background);
    let dark = Theme::dark();
    assert_eq!(dark.brightest(), dark.foreground);
}

#[test]
fn a_raised_part_has_the_box_color_in_a_light_theme_and_a_share_of_the_text_in_a_dark_one() {
    let light = Theme::light();
    assert_eq!(light.raised(0.16), light.box_background);
    let dark = Theme::dark();
    assert_eq!(
        dark.raised(0.16),
        mix(dark.foreground, dark.box_background, 0.16)
    );
}
