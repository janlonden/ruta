//! Tests of how the text of a config file becomes settings and problems.

// A color reads as the six digits of `#rrggbb`, as in the theme files.
#![allow(clippy::unreadable_literal)]

use std::path::PathBuf;

use alacritty_terminal::vte::ansi::Rgb;

use super::*;
use crate::colors::rgb;
use crate::cursor::{Cursor, Shape};
use crate::settings_sheet::{self, Setting};
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

fn parse(text: &str) -> Result<Config, ConfigError> {
    Config::parse(text, Platform::MacOs)
}

fn problems(text: &str) -> Vec<String> {
    parse(text).unwrap_err().lines()
}

#[test]
fn an_empty_file_gives_the_defaults() {
    let config = parse("").unwrap();
    assert_eq!(config, Config::defaults(Platform::MacOs));
    assert_eq!(config.grid, GridSize::new(24, 12).unwrap());
    assert_eq!(config.keys(Command::NewTerminal), Some("cmd-t"));
    assert_eq!(config.light, Theme::light());
    assert_eq!(config.dark, Theme::dark());
    assert_eq!(config.editor, None);
}

#[test]
fn the_defaults_on_linux_are_a_valid_config_with_linux_keys() {
    let config = Config::parse("", Platform::Linux).unwrap();
    assert_eq!(config.keys(Command::NewTerminal), Some("ctrl-shift-t"));
}

#[test]
fn the_defaults_on_windows_are_a_valid_config_with_windows_keys_and_cascadia_mono() {
    let config = Config::parse("", Platform::Windows).unwrap();
    assert_eq!(config.keys(Command::NewTerminal), Some("ctrl-shift-t"));
    assert_eq!(config.keys(Command::FindFile), Some("ctrl-shift-j"));
    assert_eq!(&*config.font_family, "Cascadia Mono");
}

/// Windows reserves most chords with the Win key, and `AltGr` arrives as Ctrl+Alt
/// (`docs/design.md`, Keyboard).
#[test]
fn no_windows_default_uses_the_win_key_or_ctrl_alt_with_a_character() {
    let defaults: Vec<(Command, &str)> = Command::ALL
        .into_iter()
        .map(|command| (command, command.default_keys(Platform::Windows)))
        .filter(|(_, keys)| !keys.is_empty())
        .collect();
    for (command, keys) in &defaults {
        let platform_key = |stroke: &str| {
            stroke
                .split('-')
                .any(|modifier| ["super", "win", "cmd"].contains(&modifier))
        };
        assert!(
            !keys.split_whitespace().any(platform_key),
            "{} = {keys}",
            command.name()
        );
    }
    let file = defaults
        .iter()
        .map(|(command, keys)| format!("{} = \"{keys}\"\n", command.name()))
        .collect::<Vec<_>>()
        .concat();
    let config = Config::parse(&format!("[keys]\n{file}"), Platform::Windows);
    assert!(config.is_ok(), "{config:?}");
}

#[test]
fn without_cascadia_mono_windows_draws_with_consolas() {
    let defaults = || Config::defaults(Platform::Windows);
    let installed = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let found = defaults().with_installed_font(&installed(&["Cascadia Mono", "Consolas"]));
    assert_eq!(&*found.font_family, "Cascadia Mono");
    let missing = defaults().with_installed_font(&installed(&["Consolas", "Segoe UI"]));
    assert_eq!(&*missing.font_family, "Consolas");
    let chosen = parse("[font]\nfamily = \"Iosevka\"\n").unwrap();
    assert_eq!(
        &*chosen
            .with_installed_font(&installed(&["Consolas"]))
            .font_family,
        "Iosevka"
    );
}

#[test]
fn the_keys_that_open_the_settings_sheet_pass_the_check() {
    let pass = |keys: &str, platform| {
        Config::parse(&format!("[keys]\nsettings = \"{keys}\"\n"), platform).is_ok()
    };
    assert!(pass("cmd-,", Platform::MacOs));
    assert!(pass("ctrl-alt-,", Platform::Linux));
}

#[test]
fn the_grid_size_comes_from_the_grid_table() {
    let config = parse("[grid]\ncolumns = 30\nrows = 15\n").unwrap();
    assert_eq!(config.grid, GridSize::new(30, 15).unwrap());
    let config = parse("[grid]\nrows = 6\n").unwrap();
    assert_eq!(config.grid, GridSize::new(24, 6).unwrap());
}

#[test]
fn a_grid_smaller_than_one_terminal_or_larger_than_200_cells_is_refused() {
    assert_eq!(
        problems("[grid]\ncolumns = 3\n"),
        vec!["grid.columns must be from 4 to 200, not 3"]
    );
    assert_eq!(
        problems("[grid]\nrows = 1\n"),
        vec!["grid.rows must be from 2 to 200, not 1"]
    );
    assert_eq!(
        problems("[grid]\ncolumns = 201\n"),
        vec!["grid.columns must be from 4 to 200, not 201"]
    );
}

#[test]
fn a_key_in_the_keys_table_replaces_the_default_of_that_command_only() {
    let config = parse("[keys]\nnew-terminal = \"cmd-y\"\n").unwrap();
    assert_eq!(config.keys(Command::NewTerminal), Some("cmd-y"));
    assert_eq!(config.keys(Command::CloseTerminal), Some("cmd-w"));
}

#[test]
fn an_empty_key_leaves_the_command_without_a_key() {
    let config = parse("[keys]\nquit = \"\"\n").unwrap();
    assert_eq!(config.keys(Command::Quit), None);
    assert!(
        config
            .bindings()
            .all(|(command, _)| command != Command::Quit)
    );
}

#[test]
fn renaming_has_no_key_until_the_file_gives_it_one() {
    assert_eq!(parse("").unwrap().keys(Command::RenameTerminal), None);
    let config = parse("[keys]\nrename-terminal = \"cmd-r\"\n").unwrap();
    assert_eq!(config.keys(Command::RenameTerminal), Some("cmd-r"));
}

#[test]
fn a_command_shows_its_key_as_the_platform_writes_it_or_none_without_a_key() {
    let config = parse("[keys]\nquit = \"\"\n").unwrap();
    let label = config.key_label(Command::NewTerminal, Platform::MacOs);
    assert_eq!(label.as_ref().map(KeyLabel::as_str), Some("⌘T"));
    assert_eq!(config.key_label(Command::Quit, Platform::MacOs), None);
}

#[test]
fn a_sequence_of_keystrokes_is_a_key() {
    let config = parse("[keys]\nquit = \"ctrl-k ctrl-q\"\n").unwrap();
    assert_eq!(config.keys(Command::Quit), Some("ctrl-k ctrl-q"));
}

#[test]
fn an_unknown_command_is_named() {
    assert_eq!(
        problems("[keys]\nnew-tab = \"cmd-n\"\n"),
        vec!["keys: there is no command named new-tab"]
    );
}

#[test]
fn a_key_that_does_not_exist_is_named() {
    assert_eq!(
        problems("[keys]\nnew-terminal = \"cmd-lft\"\n"),
        vec!["keys.new-terminal: cmd-lft is not a key"]
    );
    assert_eq!(
        problems("[keys]\nnew-terminal = \"hyper-t\"\n"),
        vec!["keys.new-terminal: hyper-t is not a key"]
    );
    assert_eq!(
        problems("[keys]\nnew-terminal = \"cmd-\"\n"),
        vec!["keys.new-terminal: cmd- is not a key"]
    );
}

/// GPUI on Linux reports Ctrl+Shift+1 as `ctrl-!` on a US layout, and as other symbols on
/// other layouts.
#[test]
fn on_linux_shift_and_a_digit_is_refused_with_the_key_to_use_instead() {
    let linux = |text: &str| Config::parse(text, Platform::Linux).unwrap_err().lines();
    assert_eq!(
        linux("[keys]\nrestore-minimized-1 = \"ctrl-shift-1\"\n"),
        vec![
            "keys.restore-minimized-1: Linux reports ctrl-shift-1 as the symbol that Shift and \
             1 type, such as ctrl-! on a US layout, so it never matches. Use ctrl-alt-1 instead."
        ]
    );
    assert_eq!(
        linux("[keys]\nnew-terminal = \"ctrl-k ctrl-shift-alt-2\"\n"),
        vec![
            "keys.new-terminal: Linux reports ctrl-shift-alt-2 as the symbol that Shift and 2 \
             type, such as ctrl-alt-@ on a US layout, so it never matches. Use ctrl-alt-2 \
             instead."
        ]
    );
    let mac = Config::parse(
        "[keys]\nrestore-minimized-1 = \"cmd-shift-1\"\n",
        Platform::MacOs,
    );
    assert!(mac.is_ok(), "{mac:?}");
}

/// GPUI on Windows reports Ctrl+Shift+1 as `ctrl-!` too, but it loads a binding through the
/// keyboard layout, which turns `ctrl-shift-1` into the same `ctrl-!`.
#[test]
fn on_windows_shift_and_a_digit_is_a_key() {
    let windows = Config::parse(
        "[keys]\nrename-terminal = \"ctrl-shift-1\"\n",
        Platform::Windows,
    );
    assert!(windows.is_ok(), "{windows:?}");
}

/// Windows reports `AltGr` as Ctrl+Alt, so a binding of Ctrl+Alt and a key would take the
/// character that `AltGr` and the key type, such as `@` from AltGr+2 on a Swedish layout.
#[test]
fn on_windows_ctrl_alt_and_a_key_that_types_a_character_is_refused() {
    let windows = |text: &str| Config::parse(text, Platform::Windows);
    assert_eq!(
        windows("[keys]\nrename-terminal = \"ctrl-alt-q\"\n")
            .unwrap_err()
            .lines(),
        vec![
            "keys.rename-terminal: Windows reports AltGr as Ctrl+Alt, so ctrl-alt-q takes the \
             character that AltGr and q type on some layouts, such as @ from AltGr+2 on a \
             Swedish layout. Use a key without Ctrl+Alt."
        ]
    );
    assert_eq!(
        windows("[keys]\nrename-terminal = \"ctrl-k ctrl-shift-alt-v\"\n")
            .unwrap_err()
            .lines(),
        vec![
            "keys.rename-terminal: Windows reports AltGr as Ctrl+Alt, so ctrl-shift-alt-v takes \
             the character that AltGr and v type on some layouts, such as @ from AltGr+2 on a \
             Swedish layout. Use a key without Ctrl+Alt."
        ]
    );
    for allowed in ["ctrl-alt-home", "ctrl-alt-f5", "alt-0", "ctrl-2"] {
        let config = windows(&format!("[keys]\nrename-terminal = \"{allowed}\"\n"));
        assert!(config.is_ok(), "{allowed}: {config:?}");
    }
    let linux = Config::parse(
        "[keys]\nrename-terminal = \"ctrl-alt-x\"\n",
        Platform::Linux,
    );
    assert!(linux.is_ok(), "{linux:?}");
}

#[test]
fn named_keys_function_keys_and_punctuation_are_keys() {
    let text = "[keys]\nnew-terminal = \"f5\"\nclose-terminal = \"cmd-escape\"\nquit = \"cmd-.\"\ncopy = \"ctrl-shift-pageup\"\n";
    assert!(parse(text).is_ok(), "{:?}", parse(text));
}

#[test]
fn two_commands_on_the_same_key_are_refused() {
    assert_eq!(
        problems("[keys]\nnew-terminal = \"cmd-w\"\n"),
        vec!["keys: new-terminal and close-terminal both have cmd-w"]
    );
}

#[test]
fn the_same_key_in_contexts_that_never_have_the_keyboard_together_is_no_conflict() {
    let text = "[keys]\npalette-run = \"cmd-enter\"\nsidebar-open-entry = \"cmd-enter\"\n";
    assert!(parse(text).is_ok(), "{:?}", parse(text));
}

/// The row of scopes and the switch of "Choose theme" never show in one box.
#[test]
fn the_scope_keys_share_tab_with_the_switch_of_choose_theme_and_with_no_other_palette_key() {
    assert!(parse("").is_ok());
    assert_eq!(
        problems("[keys]\npalette-next-scope = \"down\"\n"),
        vec!["keys: palette-select-next and palette-next-scope both have down"]
    );
}

/// A window key works in every context of the window, so a palette key or a files key that
/// is the same hides it there.
#[test]
fn a_window_key_that_is_also_a_key_in_the_palette_or_in_files_is_refused() {
    assert_eq!(
        problems("[keys]\nnew-terminal = \"down\"\n"),
        vec![
            "keys: new-terminal and palette-select-next both have down",
            "keys: new-terminal and sidebar-select-next both have down",
        ]
    );
}

#[test]
fn the_same_key_is_found_whatever_the_order_of_its_modifiers() {
    assert_eq!(
        problems("[keys]\ndistribute-evenly = \"alt-cmd-left\"\n"),
        vec!["keys: focus-left and distribute-evenly both have alt-cmd-left"]
    );
    assert_eq!(
        problems("[keys]\ndistribute-evenly = \"cmd-U\"\nnew-terminal = \"cmd-shift-u\"\n"),
        vec!["keys: new-terminal and distribute-evenly both have cmd-U"]
    );
}

#[test]
fn secondary_means_cmd_on_macos_and_ctrl_on_linux() {
    assert_eq!(
        problems("[keys]\ndistribute-evenly = \"secondary-t\"\n"),
        vec!["keys: new-terminal and distribute-evenly both have secondary-t"]
    );
    let linux = Config::parse("[keys]\nnew-terminal = \"secondary-t\"\n", Platform::Linux);
    assert!(linux.is_ok());
}

#[test]
fn no_two_defaults_on_one_platform_share_a_key_where_both_could_run() {
    for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
        let conflicts = Config::defaults(platform).conflicts(platform);
        assert!(conflicts.is_empty(), "{platform:?}: {conflicts:?}");
    }
}

/// "Reopen closed terminal" is rare, so on Linux it may take `ctrl-shift-alt-t`.
#[test]
fn no_default_on_linux_or_windows_has_three_modifiers_apart_from_reopening_on_linux() {
    for platform in [Platform::Linux, Platform::Windows] {
        let defaults = Config::defaults(platform);
        let bindings = defaults.bindings().filter(|(command, _)| {
            platform != Platform::Linux || *command != Command::ReopenClosedTerminal
        });
        for (command, keys) in bindings {
            let strokes = parse_keys(keys, platform).unwrap();
            assert!(
                strokes
                    .iter()
                    .all(|stroke| stroke.modifier_names(platform).count() < 3),
                "{platform:?}: {} has {keys}",
                command.name(),
            );
        }
    }
}

#[test]
fn the_font_has_a_family_and_a_size() {
    let config = parse("[font]\nfamily = \"JetBrains Mono\"\nsize = 14.5\n").unwrap();
    assert_eq!(&*config.font_family, "JetBrains Mono");
    assert_eq!(config.font_size, 14.5);
    let config = parse("[font]\nsize = 15\n").unwrap();
    assert_eq!(&*config.font_family, ".AppleSystemUIFontMonospaced");
    assert_eq!(config.font_size, 15.);
}

#[test]
fn sf_mono_on_macos_is_the_systems_monospace_font_which_the_settings_sheet_shows_by_that_name() {
    let config = parse("[font]\nfamily = \"SF Mono\"\n").unwrap();
    assert_eq!(&*config.font_family, ".AppleSystemUIFontMonospaced");
    let config = Config::parse("[font]\nfamily = \"SF Mono\"\n", Platform::Linux).unwrap();
    assert_eq!(&*config.font_family, "SF Mono");
}

#[test]
fn the_default_font_on_linux_is_one_that_most_distributions_install() {
    let config = Config::parse("[font]\nsize = 15\n", Platform::Linux).unwrap();
    assert_eq!(&*config.font_family, "DejaVu Sans Mono");
}

#[test]
fn a_font_size_outside_6_to_72_is_refused() {
    assert_eq!(
        problems("[font]\nsize = 3\n"),
        vec!["font.size must be from 6 to 72, not 3"]
    );
    assert_eq!(
        problems("[font]\nfamily = \"\"\n"),
        vec!["font.family must not be empty"]
    );
}

#[test]
fn the_scrollback_is_10_000_lines_unless_the_file_sets_0_to_100_000() {
    assert_eq!(parse("").unwrap().scrollback, 10_000);
    assert_eq!(parse("scrollback = 0\n").unwrap().scrollback, 0);
    assert_eq!(parse("scrollback = 10000\n").unwrap().scrollback, 10_000);
    assert_eq!(parse("scrollback = 100000\n").unwrap().scrollback, 100_000);
}

#[test]
fn a_scrollback_outside_0_to_100_000_is_refused() {
    assert_eq!(
        problems("scrollback = -1\n"),
        vec!["scrollback must be from 0 to 100000, not -1"]
    );
    assert_eq!(
        problems("scrollback = 100001\n"),
        vec!["scrollback must be from 0 to 100000, not 100001"]
    );
}

#[test]
fn a_color_replaces_the_same_color_of_its_theme_only() {
    let config = parse("[colors.dark]\naccent = \"#ff0000\"\n").unwrap();
    assert_eq!(config.dark.accent, RED);
    assert_eq!(config.dark.cursor, Theme::dark().cursor);
    assert_eq!(config.light, Theme::light());
}

#[test]
fn every_color_of_a_theme_can_be_set() {
    let ansi: Vec<String> = (0..16).map(|i| format!("\"#0000{i:02x}\"")).collect();
    let text = format!(
        "[colors.light]\nwindow-background = \"#ff0000\"\nunfocused-terminal-background = \"#ff0000\"\nterminal-background = \"#FF0000\"\nbox-background = \"#ff0000\"\nforeground = \"#ff0000\"\ndim = \"#ff0000\"\naccent = \"#ff0000\"\ncursor = \"#ff0000\"\nansi = [{}]\n",
        ansi.join(", ")
    );
    let light = parse(&text).unwrap().light;
    for color in [
        light.window_background,
        light.unfocused_terminal_background,
        light.terminal_background,
        light.box_background,
        light.foreground,
        light.dim,
        light.accent,
        light.cursor,
    ] {
        assert_eq!(color, RED);
    }
    assert_eq!(light.ansi[15], Rgb { r: 0, g: 0, b: 15 });
}

#[test]
fn a_border_color_is_refused_because_no_hairline_is_drawn() {
    let problems = problems("[colors.light]\nborder = \"#ff0000\"\n");
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with("line 2: unknown field `border`"),
        "{problems:?}"
    );
}

#[test]
fn a_color_that_is_not_hex_or_a_palette_of_the_wrong_length_is_refused() {
    assert_eq!(
        problems("[colors.light]\naccent = \"red\"\n"),
        vec!["colors.light.accent: red is not a color like #4271ae"]
    );
    assert_eq!(
        problems("[colors.dark]\nansi = [\"#000000\"]\n"),
        vec!["colors.dark.ansi must have 16 colors, not 1"]
    );
}

#[test]
fn a_color_with_a_sign_is_refused() {
    assert_eq!(
        problems("[colors.light]\naccent = \"#+12345\"\n"),
        vec!["colors.light.accent: #+12345 is not a color like #4271ae"]
    );
}

/// The config in `text` with the user's theme files `themes`, each a name and its text.
fn parse_with_themes(text: &str, themes: &[(&str, &str)]) -> Result<Config, ConfigError> {
    let themes: BTreeMap<String, String> = themes
        .iter()
        .map(|(name, text)| ((*name).to_string(), (*text).to_string()))
        .collect();
    Config::parse_with_themes(text, &themes, Platform::MacOs)
}

#[test]
fn the_theme_table_names_a_built_in_theme_for_each_appearance() {
    let config = parse("[theme]\nlight = \"Solarized\"\ndark = \"Dracula\"\n").unwrap();
    assert_eq!(config.light.terminal_background, rgb(0xfdf6e3));
    assert_eq!(config.dark.terminal_background, rgb(0x282a36));
}

#[test]
fn a_theme_name_that_the_appearance_lacks_is_a_problem_that_lists_the_names() {
    assert_eq!(
        problems("[theme]\nlight = \"Nord\"\n"),
        vec![
            "theme.light: Nord is not a theme for light. The themes for light are Ruta, \
             Catppuccin, Dracula, Gruvbox, Rosé Pine, Solarized and Tokyo Night."
        ]
    );
}

#[test]
fn the_colors_table_applies_on_top_of_the_theme_in_use() {
    let config = parse("[theme]\ndark = \"Nord\"\n[colors.dark]\naccent = \"#ff0000\"\n").unwrap();
    assert_eq!(config.dark.accent, RED);
    assert_eq!(config.dark.terminal_background, rgb(0x3b4252));
}

#[test]
fn a_theme_file_of_the_user_is_a_theme_and_its_problems_are_problems_of_the_config() {
    let paper = ("paper", "[light]\nterminal-background = \"#ff0000\"\n");
    let config = parse_with_themes("[theme]\nlight = \"paper\"\n", &[paper]).unwrap();
    assert_eq!(config.light.terminal_background, RED);

    let broken = ("ember", "[dark]\naccent = \"red\"\n");
    assert_eq!(
        parse_with_themes("", &[broken]).unwrap_err().lines(),
        vec!["themes/ember.toml: dark.accent: red is not a color like #4271ae"]
    );
}

#[test]
fn the_config_names_the_themes_in_use_and_gives_any_theme_with_the_colors_table_on_top() {
    let paper = ("paper", "[light]\nterminal-background = \"#ff0000\"\n");
    let text = "[theme]\ndark = \"Nord\"\n[colors.light]\naccent = \"#ff0000\"\n";
    let config = parse_with_themes(text, &[paper]).unwrap();
    assert_eq!(config.theme_name(Appearance::Light), "Ruta");
    assert_eq!(config.theme_name(Appearance::Dark), "Nord");

    let alucard = config.theme("Dracula", Appearance::Light).unwrap();
    assert_eq!(alucard.terminal_background, rgb(0xfffbeb));
    assert_eq!(alucard.accent, RED);
    let dracula = config.theme("Dracula", Appearance::Dark).unwrap();
    assert_eq!(dracula.accent, rgb(0xbd93f9));
    assert_eq!(
        config
            .theme("paper", Appearance::Light)
            .unwrap()
            .terminal_background,
        RED
    );
    assert_eq!(config.theme("Nord", Appearance::Light), None);

    assert_eq!(config.theme_names(Appearance::Light).last(), Some(&"paper"));
    assert!(config.is_own_theme("paper", Appearance::Light));
    assert!(!config.is_own_theme("Dracula", Appearance::Light));
}

#[test]
fn theme_mode_follows_the_system_by_default_and_the_file_can_force_light_or_dark() {
    assert_eq!(parse("").unwrap().theme_mode, ThemeMode::System);
    assert_eq!(
        parse("theme-mode = \"system\"\n").unwrap().theme_mode,
        ThemeMode::System
    );
    assert_eq!(
        parse("theme-mode = \"light\"\n").unwrap().theme_mode,
        ThemeMode::Light
    );
    assert_eq!(
        parse("theme-mode = \"dark\"\n").unwrap().theme_mode,
        ThemeMode::Dark
    );
}

#[test]
fn a_theme_mode_or_a_font_size_of_the_wrong_type_is_a_problem_that_names_its_key() {
    assert_eq!(
        problems("theme-mode = \"night\"\n"),
        vec!["theme-mode must be system, light or dark, not night"]
    );
    assert_eq!(
        problems("theme-mode = 1\n"),
        vec!["theme-mode must be system, light or dark, not 1"]
    );
    assert_eq!(
        problems("[font]\nsize = \"big\"\n"),
        vec!["font.size must be a number, not big"]
    );
    assert_eq!(
        problems("theme-mode = true\n[font]\nsize = [12]\n"),
        vec![
            "font.size must be a number, not [12]",
            "theme-mode must be system, light or dark, not true"
        ]
    );
}

#[test]
fn a_value_of_the_wrong_type_for_a_row_of_the_settings_sheet_is_a_problem_that_names_its_key() {
    let cases = [
        (
            Setting::CheckForUpdates,
            "check-for-updates = \"no\"\n",
            "check-for-updates must be true or false, not no",
        ),
        (
            Setting::ShellIntegration,
            "shell-integration = 1\n",
            "shell-integration must be true or false, not 1",
        ),
        (
            Setting::OptionAsMeta,
            "option-as-meta = \"yes\"\n",
            "option-as-meta must be true or false, not yes",
        ),
        (
            Setting::Shell,
            "shell = \"/bin/zsh\"\n",
            r#"shell must be a list of words, as in shell = ["/bin/zsh", "-l"], not /bin/zsh"#,
        ),
        (
            Setting::Shell,
            "shell = [\"zsh\", 1]\n",
            r#"shell must be a list of words, as in shell = ["/bin/zsh", "-l"], not ["zsh", 1]"#,
        ),
        (
            Setting::Editor,
            "editor = 1\n",
            "editor must be a string, not 1",
        ),
        (
            Setting::FontFamily,
            "[font]\nfamily = 12\n",
            "font.family must be a string, not 12",
        ),
        (
            Setting::ThemeLight,
            "[theme]\nlight = 1\n",
            "theme.light must be a string, not 1",
        ),
        (
            Setting::ThemeDark,
            "[theme]\ndark = true\n",
            "theme.dark must be a string, not true",
        ),
    ];
    for (setting, text, problem) in cases {
        let error = parse(text).unwrap_err();
        assert_eq!(error.clone().lines(), vec![problem], "{text}");
        assert_eq!(
            settings_sheet::problem(setting, &error.problems),
            Some(problem),
            "{text}"
        );
    }
}

#[test]
fn a_value_of_the_wrong_type_shows_its_problem_on_its_row_of_the_settings_sheet_and_on_no_other() {
    for setting in Setting::ALL {
        // No setting takes a date.
        let problems = parse(&format!("{} = 1979-05-27\n", setting.key()))
            .unwrap_err()
            .problems;
        assert_eq!(problems.len(), 1, "{problems:?}");
        for row in Setting::ALL {
            assert_eq!(
                settings_sheet::problem(row, &problems),
                (row == setting).then_some(problems[0].text.as_str()),
                "{row:?}"
            );
        }
    }
}

#[test]
fn a_problem_names_its_key_or_the_table_of_the_keys_that_it_is_about() {
    let cases = [
        ("[grid]\ncolumns = 2\n", Some("grid.columns")),
        ("scrollback = -1\n", Some("scrollback")),
        ("[cursor]\nblink = 0\n", Some("cursor.blink")),
        (
            "[colors.light]\naccent = \"red\"\n",
            Some("colors.light.accent"),
        ),
        ("[colors.dark]\nansi = []\n", Some("colors.dark.ansi")),
        ("[env]\nLINES = 40\n", Some("env.LINES")),
        ("[env]\n\"A=B\" = \"yes\"\n", Some("env")),
        ("[keys]\nquit = \"cmd-lft\"\n", Some("keys.quit")),
        ("[keys]\nnew-tab = \"cmd-n\"\n", Some("keys")),
        // "Close terminal" has the key too.
        ("[keys]\nnew-terminal = \"cmd-w\"\n", Some("keys")),
        ("editor = = 1\n", None),
        ("font = 12\n", None),
    ];
    for (text, key) in cases {
        let problems = parse(text).unwrap_err().problems;
        let keys: Vec<Option<&str>> = problems
            .iter()
            .map(|problem| problem.key.as_deref())
            .collect();
        assert_eq!(keys, [key], "{text}");
    }
    let broken = ("ember", "[dark]\naccent = \"red\"\n");
    let problems = parse_with_themes("", &[broken]).unwrap_err().problems;
    assert_eq!(problems[0].key, None);
}

/// A value that the file may give `setting`, as TOML writes it.
fn allowed_value(setting: Setting) -> &'static str {
    match setting {
        Setting::FontFamily => r#""Menlo""#,
        Setting::FontSize => "14",
        Setting::ThemeMode => r#""system""#,
        Setting::ThemeLight | Setting::ThemeDark => r#""Ruta""#,
        Setting::Shell => r#"["/bin/sh"]"#,
        Setting::ShellIntegration | Setting::CheckForUpdates => "true",
        Setting::OptionAsMeta => "false",
        Setting::Editor => r#""vim""#,
        Setting::NotifyAfterSeconds => "10",
    }
}

#[test]
fn a_file_sets_the_key_of_a_setting_that_it_holds_and_no_other_also_with_the_default_value() {
    for setting in Setting::ALL {
        let text = format!("{} = {}\n", setting.key(), allowed_value(setting));
        let config = parse(&text).unwrap();
        for row in Setting::ALL {
            assert_eq!(config.sets(row.key()), row == setting, "{text}{row:?}");
        }
    }
}

#[test]
fn the_editor_command_is_kept() {
    let config = parse("editor = \"nvim\"\n").unwrap();
    assert_eq!(config.editor.as_deref(), Some("nvim"));
}

#[test]
fn an_empty_editor_is_refused() {
    for text in [r#"editor = """#, r#"editor = "  ""#] {
        assert_eq!(problems(text), ["editor must not be empty"], "{text}");
    }
}

#[test]
fn the_editor_command_keeps_its_placeholders() {
    let config = parse("editor = \"hx {file}:{line}:{column}\"\n").unwrap();
    assert_eq!(config.editor.as_deref(), Some("hx {file}:{line}:{column}"));
}

#[test]
fn an_unknown_placeholder_in_the_editor_command_is_refused() {
    assert_eq!(
        problems(r#"editor = "hx {path}:{line} {Row}""#),
        [
            "editor: there is no placeholder {path}, only {file}, {line} and {column}",
            "editor: there is no placeholder {Row}, only {file}, {line} and {column}",
        ]
    );
}

#[test]
fn the_shell_is_a_program_with_its_arguments_and_unset_by_default() {
    assert_eq!(parse("").unwrap().shell, None);
    let config = parse(r#"shell = ['C:\Program Files\Git\bin\bash.exe', "-l"]"#).unwrap();
    assert_eq!(
        config.shell,
        Some(Shell {
            program: r"C:\Program Files\Git\bin\bash.exe".into(),
            args: vec!["-l".into()],
        })
    );
}

#[test]
fn a_shell_without_a_program_is_refused() {
    for text in ["shell = []", r#"shell = ["", "-l"]"#, r#"shell = [" "]"#] {
        assert_eq!(
            problems(text),
            [r#"shell must start with a program, as in shell = ["/bin/zsh", "-l"]"#],
            "{text}"
        );
    }
}

#[test]
fn a_shell_program_that_does_not_exist_is_refused() {
    let config = parse(r#"shell = ["nushell", "-l"]"#).unwrap();
    assert_eq!(
        config
            .clone()
            .with_shell_found(|program| program == "nushell"),
        Ok(config.clone())
    );
    assert_eq!(
        config.with_shell_found(|_| false).unwrap_err().lines(),
        ["shell: nushell is neither a file that can run nor a program on PATH"]
    );
    let defaults = Config::defaults(Platform::MacOs);
    assert_eq!(
        defaults
            .clone()
            .with_shell_found(|_| unreachable!("no shell to look for")),
        Ok(defaults)
    );
}

#[test]
fn font_fallbacks_keep_their_order_and_are_empty_by_default() {
    assert!(parse("").unwrap().font_fallbacks.is_empty());
    let config =
        parse("[font]\nfallbacks = [\"Symbols Nerd Font Mono\", \"Apple Color Emoji\"]\n").unwrap();
    assert_eq!(
        *config.font_fallbacks,
        ["Symbols Nerd Font Mono", "Apple Color Emoji"]
    );
}

#[test]
fn ligatures_are_on_by_default_and_the_file_can_turn_them_off() {
    assert!(parse("").unwrap().ligatures);
    assert!(!parse("[font]\nligatures = false\n").unwrap().ligatures);
    assert!(parse("[font]\nligatures = true\n").unwrap().ligatures);
}

#[test]
fn option_as_meta_sets_the_option_key_and_is_off_by_default() {
    assert_eq!(parse("").unwrap().option_key, OptionKey::Character);
    let config = parse("option-as-meta = true\n").unwrap();
    assert_eq!(config.option_key, OptionKey::Meta);
    let config = parse("option-as-meta = false\n").unwrap();
    assert_eq!(config.option_key, OptionKey::Character);
}

#[test]
fn shell_integration_is_on_by_default_and_the_file_can_turn_it_off() {
    assert_eq!(parse("").unwrap().shell_integration, ShellIntegration::On);
    let off = parse("shell-integration = false\n").unwrap();
    assert_eq!(off.shell_integration, ShellIntegration::Off);
    assert!(off.sets(SHELL_INTEGRATION));
}

#[test]
fn the_cursor_is_a_steady_block_until_the_file_sets_its_shape_or_blink() {
    let steady_block = Cursor {
        shape: Shape::Block,
        blink: false,
    };
    assert_eq!(parse("").unwrap().cursor, steady_block);
    assert_eq!(
        parse("[cursor]\nshape = \"bar\"\nblink = true\n")
            .unwrap()
            .cursor,
        Cursor {
            shape: Shape::Bar,
            blink: true,
        }
    );
    assert_eq!(
        parse("[cursor]\nshape = \"underline\"\n").unwrap().cursor,
        Cursor {
            shape: Shape::Underline,
            blink: false,
        }
    );
    assert_eq!(
        parse("[cursor]\nblink = true\n").unwrap().cursor,
        Cursor {
            shape: Shape::Block,
            blink: true,
        }
    );
    assert_eq!(
        parse("[cursor]\nblink = false\n").unwrap().cursor,
        steady_block
    );
}

#[test]
fn a_cursor_shape_or_blink_of_the_wrong_value_is_a_problem_that_names_its_key() {
    assert_eq!(
        problems("[cursor]\nshape = \"beam\"\n"),
        vec!["cursor.shape must be block, bar or underline, not beam"]
    );
    assert_eq!(
        problems("[cursor]\nblink = \"yes\"\n"),
        vec!["cursor.blink must be true or false, not yes"]
    );
    assert_eq!(
        problems("[cursor]\nshape = 1\nblink = 0\n"),
        vec![
            "cursor.shape must be block, bar or underline, not 1",
            "cursor.blink must be true or false, not 0",
        ]
    );
}

#[test]
fn check_for_updates_is_on_by_default_and_the_file_can_turn_it_off() {
    assert!(parse("").unwrap().check_for_updates);
    assert!(
        !parse("check-for-updates = false\n")
            .unwrap()
            .check_for_updates
    );
    assert!(
        parse("check-for-updates = true\n")
            .unwrap()
            .check_for_updates
    );
}

#[test]
fn the_env_table_holds_the_variables_of_every_new_shell_and_is_empty_by_default() {
    assert!(parse("").unwrap().env.is_empty());
    let config = parse("[env]\nEDITOR = \"hx\"\nLANG = \"sv_SE.UTF-8\"\n").unwrap();
    assert_eq!(
        config.env,
        BTreeMap::from([
            ("EDITOR".to_string(), "hx".to_string()),
            ("LANG".to_string(), "sv_SE.UTF-8".to_string()),
        ])
    );
}

#[test]
fn a_variable_of_the_env_table_that_is_not_a_string_is_refused() {
    assert_eq!(
        problems("[env]\nLINES = 40\n"),
        ["env.LINES must be a string, not 40"]
    );
}

#[test]
fn a_variable_of_the_env_table_without_a_name_or_with_an_equals_sign_in_it_is_refused() {
    assert_eq!(
        problems("[env]\n\"\" = \"yes\"\n\"A=B\" = \"yes\"\n"),
        [
            "env: a variable needs a name, as in EDITOR = \"hx\"",
            "env: A=B is not a variable's name, because a name holds no =",
        ]
    );
}

#[test]
fn an_unknown_setting_names_its_line() {
    let problems = problems("[grid]\ncolums = 30\n");
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with("line 2: unknown field `colums`"),
        "{problems:?}"
    );
}

#[test]
fn a_file_that_is_not_toml_names_its_line() {
    let problems = problems("[grid]\ncolumns = = 3\n");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("line 2: "), "{problems:?}");
}

#[test]
fn every_problem_is_listed() {
    let problems = problems("[grid]\ncolumns = 2\n[keys]\nquit = \"cmd-lft\"\n");
    assert_eq!(
        problems,
        vec![
            "grid.columns must be from 4 to 200, not 2",
            "keys.quit: cmd-lft is not a key",
        ]
    );
}

#[test]
fn a_key_reads_with_symbols_on_macos_and_words_on_linux() {
    assert_eq!(key_label("cmd-shift-p", Platform::MacOs), "⇧⌘P");
    assert_eq!(key_label("cmd-alt-left", Platform::MacOs), "⌥⌘←");
    assert_eq!(key_label("cmd-ctrl-down", Platform::MacOs), "⌃⌘↓");
    assert_eq!(key_label("ctrl-k ctrl-s", Platform::MacOs), "⌃K ⌃S");
    assert_eq!(key_label("ctrl-shift-p", Platform::Linux), "Ctrl+Shift+P");
    assert_eq!(
        key_label("ctrl-shift-super-left", Platform::Linux),
        "Ctrl+Shift+Super+Left"
    );
    assert_eq!(key_label("secondary-t", Platform::Linux), "Ctrl+T");
    assert_eq!(
        key_label("ctrl-shift-super-left", Platform::Windows),
        "Ctrl+Shift+Win+Left"
    );
    assert_eq!(key_label("secondary-t", Platform::Windows), "Ctrl+T");
}

#[test]
fn page_up_and_page_down_read_as_the_design_writes_them() {
    assert_eq!(key_label("shift-pageup", Platform::MacOs), "⇧PageUp");
    assert_eq!(key_label("shift-pagedown", Platform::MacOs), "⇧PageDown");
    assert_eq!(key_label("pageup", Platform::Linux), "PageUp");
    assert_eq!(
        key_label("shift-pagedown", Platform::Linux),
        "Shift+PageDown"
    );
    assert_eq!(key_label("ctrl-pageup", Platform::Windows), "Ctrl+PageUp");
}

#[test]
fn a_key_shows_as_one_cap_per_modifier_and_one_for_the_key() {
    let caps = |keys, platform| {
        key_label(keys, platform)
            .caps()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(caps("cmd-shift-p", Platform::MacOs), ["⇧", "⌘", "P"]);
    assert_eq!(caps("cmd-alt-left", Platform::MacOs), ["⌥", "⌘", "←"]);
    assert_eq!(caps("fn-f1", Platform::MacOs), ["fn", "F1"]);
    assert_eq!(caps("ctrl-k ctrl-s", Platform::MacOs), ["⌃", "K", "⌃", "S"]);
    assert_eq!(caps("escape", Platform::Linux), ["Escape"]);
    assert_eq!(
        caps("ctrl-shift-p", Platform::Linux),
        ["Ctrl", "Shift", "P"]
    );
    assert_eq!(
        caps("ctrl-shift-super-left", Platform::Windows),
        ["Ctrl", "Shift", "Win", "Left"]
    );
}

#[test]
fn a_key_with_another_last_key_keeps_its_modifiers_caps() {
    let label = key_label("cmd-a", Platform::MacOs).with_key("click");
    assert_eq!(label, "⌘click");
    assert_eq!(label.caps().collect::<Vec<_>>(), ["⌘", "click"]);
    let label = key_label("ctrl-a", Platform::Linux).with_key("click");
    assert_eq!(label, "Ctrl+click");
    assert_eq!(label.caps().collect::<Vec<_>>(), ["Ctrl", "click"]);
}

#[test]
fn on_windows_the_file_lives_in_the_ruta_folder_of_app_data() {
    assert_eq!(
        windows_file_path(Some("/Users/jan/AppData/Roaming".into())),
        PathBuf::from("/Users/jan/AppData/Roaming/ruta/config.toml")
    );
}

#[test]
fn the_file_lives_in_the_ruta_folder_of_the_config_folder_when_it_is_an_absolute_path() {
    assert_eq!(
        file_path(Some("/home/jan".into()), None),
        PathBuf::from("/home/jan/.config/ruta/config.toml")
    );
    assert_eq!(
        file_path(Some("/home/jan".into()), Some("/tmp/xdg".into())),
        PathBuf::from("/tmp/xdg/ruta/config.toml")
    );
    assert_eq!(
        file_path(Some("/home/jan".into()), Some("".into())),
        PathBuf::from("/home/jan/.config/ruta/config.toml")
    );
    // The XDG spec says to ignore a relative path.
    assert_eq!(
        file_path(Some("/home/jan".into()), Some("cfg".into())),
        PathBuf::from("/home/jan/.config/ruta/config.toml")
    );
}

#[test]
fn notify_after_seconds_is_10_by_default_and_takes_whole_seconds_from_0_to_86400() {
    let seconds = |text: &str| parse(text).unwrap().notify_after.as_secs();
    assert_eq!(seconds(""), 10);
    assert_eq!(seconds("notify-after-seconds = 0\n"), 0);
    assert_eq!(seconds("notify-after-seconds = 86400\n"), 86_400);
    assert!(
        parse("notify-after-seconds = 30\n")
            .unwrap()
            .sets(NOTIFY_AFTER_SECONDS)
    );

    let refused = "notify-after-seconds must be a whole number from 0 to 86400";
    assert_eq!(
        problems("notify-after-seconds = 86401\n"),
        vec![format!("{refused}, not 86401")]
    );
    assert_eq!(
        problems("notify-after-seconds = -1\n"),
        vec![format!("{refused}, not -1")]
    );
    assert_eq!(
        problems("notify-after-seconds = 1.5\n"),
        vec![format!("{refused}, not 1.5")]
    );
    assert_eq!(
        problems("notify-after-seconds = \"ten\"\n"),
        vec![format!("{refused}, not ten")]
    );
}
