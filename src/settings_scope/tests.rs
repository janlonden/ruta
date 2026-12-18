//! Tests of the scope Settings' rows, its query and selection, and what Enter and a typed value
//! ask of it.

use super::*;
use crate::config::{Config, Problem};
use crate::list::{Key, Reply};
use crate::shell_program::Shell;

mod edit;

fn defaults() -> Defaults {
    Defaults::new(
        Shell {
            program: "/bin/zsh".into(),
            args: vec!["-l".into()],
        },
        "${EDITOR:-vi}",
    )
}

fn labels(scope: &SettingsScope) -> Vec<&'static str> {
    scope
        .rows()
        .iter()
        .map(|row| match row {
            Row::Setting(setting) => setting.label(),
            Row::OpenConfig => "Open the config file",
        })
        .collect()
}

#[test]
fn the_scope_lists_each_setting_then_the_config_file() {
    assert_eq!(
        labels(&SettingsScope::new(Platform::MacOs)),
        [
            "Font",
            "Font size",
            "Appearance",
            "Theme for light",
            "Theme for dark",
            "Shell",
            "Shell integration",
            "Option as Meta",
            "Editor",
            "Check for updates",
            "Notify after seconds",
            "Open the config file",
        ]
    );
}

#[test]
fn option_as_meta_is_a_row_on_macos_only() {
    for platform in [Platform::Linux, Platform::Windows] {
        let scope = SettingsScope::new(platform);
        assert!(!labels(&scope).contains(&"Option as Meta"), "{platform:?}");
    }
}

#[test]
fn the_query_keeps_the_rows_whose_label_key_or_explanation_has_it() {
    let scope = SettingsScope::new(Platform::MacOs);
    assert_eq!(
        labels(&scope.clone().with_query("SIZE")),
        ["Font size", "Open the config file"]
    );
    assert_eq!(
        labels(&scope.clone().with_query("check-for")),
        ["Check for updates", "Open the config file"]
    );
    assert_eq!(
        labels(&scope.with_query("{line}")),
        ["Editor", "Open the config file"]
    );
}

#[test]
fn a_new_query_selects_the_first_row() {
    let scope = SettingsScope::new(Platform::MacOs)
        .select_next()
        .select_next()
        .with_query("e");
    assert_eq!(scope.selected_index(), 0);
}

#[test]
fn the_selection_moves_down_and_up_and_wraps_around() {
    let scope = SettingsScope::new(Platform::Linux);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontFamily));
    let scope = scope.select_next();
    assert_eq!(scope.selected(), Row::Setting(Setting::FontSize));
    let scope = scope.select_previous().select_previous();
    assert_eq!(scope.selected(), Row::OpenConfig);
    assert_eq!(scope.select_next().selected_index(), 0);
}

#[test]
fn enter_chooses_the_selected_row_and_esc_closes_the_palette() {
    let scope = SettingsScope::new(Platform::MacOs).select_next();
    let (_, reply) = scope.clone().take(Key::Confirm);
    assert_eq!(reply, Reply::Chosen(Row::Setting(Setting::FontSize)));
    let (_, reply) = scope.take(Key::Dismiss);
    assert_eq!(reply, Reply::Dismissed);
}

#[test]
fn enter_on_a_switch_writes_the_other_value() {
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        enter(Row::Setting(Setting::CheckForUpdates), &config),
        Step::Write(Setting::CheckForUpdates, Written::Bool(false))
    );
    assert_eq!(
        enter(Row::Setting(Setting::OptionAsMeta), &config),
        Step::Write(Setting::OptionAsMeta, Written::Bool(true))
    );
    assert_eq!(
        enter(Row::Setting(Setting::ShellIntegration), &config),
        Step::Write(Setting::ShellIntegration, Written::Bool(false))
    );
}

#[test]
fn enter_on_the_appearance_writes_the_next_mode_and_wraps_around() {
    let step = |text: &str| {
        let config = Config::parse(text, Platform::Linux).unwrap();
        enter(Row::Setting(Setting::ThemeMode), &config)
    };
    let write = |mode: &str| Step::Write(Setting::ThemeMode, Written::Text(mode.into()));
    assert_eq!(step(""), write("light"));
    assert_eq!(step("theme-mode = \"light\""), write("dark"));
    assert_eq!(step("theme-mode = \"dark\""), write("system"));
}

#[test]
fn enter_on_a_theme_opens_choose_theme_on_its_appearance() {
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        enter(Row::Setting(Setting::ThemeLight), &config),
        Step::ChooseTheme(Appearance::Light)
    );
    assert_eq!(
        enter(Row::Setting(Setting::ThemeDark), &config),
        Step::ChooseTheme(Appearance::Dark)
    );
}

#[test]
fn a_theme_that_the_file_leaves_out_shows_its_name_dim() {
    let defaults = defaults();
    let config = Config::parse("[theme]\ndark = \"Nord\"\n", Platform::MacOs).unwrap();
    assert_eq!(
        value(Setting::ThemeLight, &config, &defaults),
        Value::theme("Ruta", true)
    );
    assert_eq!(
        value(Setting::ThemeDark, &config, &defaults),
        Value::theme("Nord", false)
    );
    assert_eq!(Setting::ThemeDark.key(), "theme.dark");
}

#[test]
fn enter_on_a_text_starts_editing_and_on_the_config_file_opens_it() {
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        enter(Row::Setting(Setting::Editor), &config),
        Step::Edit(Setting::Editor)
    );
    assert_eq!(
        enter(Row::Setting(Setting::FontSize), &config),
        Step::Edit(Setting::FontSize)
    );
    assert_eq!(enter(Row::OpenConfig, &config), Step::OpenConfig);
}

#[test]
fn a_value_the_file_leaves_out_shows_the_default_dim() {
    let config = Config::defaults(Platform::MacOs);
    let defaults = defaults();
    let shown = |setting| value(setting, &config, &defaults);
    assert_eq!(shown(Setting::FontFamily), Value::text("SF Mono", true));
    assert_eq!(shown(Setting::FontSize), Value::number("12", true));
    assert_eq!(shown(Setting::Shell), Value::text("/bin/zsh -l", true));
    assert_eq!(shown(Setting::Editor), Value::text("${EDITOR:-vi}", true));
    assert_eq!(shown(Setting::OptionAsMeta), Value::switch(false, true));
    assert_eq!(shown(Setting::CheckForUpdates), Value::switch(true, true));
    assert_eq!(shown(Setting::ShellIntegration), Value::switch(true, true));
    assert_eq!(
        shown(Setting::ThemeMode),
        Value::choice(&["system", "light", "dark"], 0, true)
    );
}

#[test]
fn a_value_the_file_sets_shows_in_the_text_color() {
    let text = "editor = \"hx {file}\"\nshell = [\"/bin/bash\", \"--rcfile\", \"my rc\"]\n\
                option-as-meta = true\n[font]\nfamily = \"Menlo\"\nsize = 13.5\n";
    let config = Config::parse(text, Platform::MacOs).unwrap();
    let defaults = defaults();
    let shown = |setting| value(setting, &config, &defaults);
    assert_eq!(shown(Setting::FontFamily), Value::text("Menlo", false));
    assert_eq!(shown(Setting::FontSize), Value::number("13.5", false));
    assert_eq!(
        shown(Setting::Shell),
        Value::text("/bin/bash --rcfile \"my rc\"", false)
    );
    assert_eq!(shown(Setting::Editor), Value::text("hx {file}", false));
    assert_eq!(shown(Setting::OptionAsMeta), Value::switch(true, false));
    let config = Config::parse("theme-mode = \"dark\"", Platform::MacOs).unwrap();
    assert_eq!(
        value(Setting::ThemeMode, &config, &defaults),
        Value::choice(&["system", "light", "dark"], 2, false)
    );
}

#[test]
fn a_value_the_file_sets_shows_in_the_text_color_when_it_is_the_default_too() {
    let text = "theme-mode = \"system\"\noption-as-meta = false\ncheck-for-updates = true\n\
                editor = \"vi {file}\"\n[font]\nfamily = \"SF Mono\"\nsize = 12\n\
                [theme]\nlight = \"Ruta\"\n";
    let config = Config::parse(text, Platform::MacOs).unwrap();
    let defaults = defaults();
    let shown = |setting| value(setting, &config, &defaults);
    assert_eq!(shown(Setting::FontFamily), Value::text("SF Mono", false));
    assert_eq!(shown(Setting::FontSize), Value::number("12", false));
    assert_eq!(shown(Setting::Editor), Value::text("vi {file}", false));
    assert_eq!(shown(Setting::ThemeLight), Value::theme("Ruta", false));
    assert_eq!(shown(Setting::ThemeDark), Value::theme("Ruta", true));
    assert_eq!(shown(Setting::OptionAsMeta), Value::switch(false, false));
    assert_eq!(shown(Setting::CheckForUpdates), Value::switch(true, false));
    assert_eq!(
        shown(Setting::ThemeMode),
        Value::choice(&["system", "light", "dark"], 0, false)
    );
}

#[test]
fn a_whole_font_size_is_written_as_an_integer_and_another_as_a_float() {
    assert_eq!(
        commit(Setting::FontSize, " 14 ", "12"),
        Commit::Write(Written::Integer(14))
    );
    assert_eq!(
        commit(Setting::FontSize, "13.5", "12"),
        Commit::Write(Written::Float(13.5))
    );
}

#[test]
fn a_whole_font_size_typed_with_a_decimal_point_or_an_exponent_is_written_as_an_integer() {
    assert_eq!(
        commit(Setting::FontSize, "14.0", "12"),
        Commit::Write(Written::Integer(14))
    );
    assert_eq!(
        commit(Setting::FontSize, "1.4e1", "12"),
        Commit::Write(Written::Integer(14))
    );
    assert_eq!(
        commit(Setting::FontSize, "12.5", "12"),
        Commit::Write(Written::Float(12.5))
    );
    assert_eq!(
        commit(Setting::FontSize, "1e300", "12"),
        Commit::Write(Written::Float(1e300))
    );
}

#[test]
fn a_font_size_that_is_no_number_is_refused_without_a_write() {
    assert_eq!(
        commit(Setting::FontSize, "big", "12"),
        Commit::Refused("font.size must be a number, not big".into())
    );
    assert_eq!(
        commit(Setting::FontSize, "", "12"),
        Commit::Refused("font.size must be a number".into())
    );
}

#[test]
fn an_unchanged_text_writes_nothing() {
    assert_eq!(commit(Setting::Editor, "vim", "vim"), Commit::Unchanged);
    assert_eq!(commit(Setting::Editor, "vim ", "vim "), Commit::Unchanged);
    assert_eq!(
        commit(Setting::FontFamily, "SF Mono ", "SF Mono"),
        Commit::Unchanged
    );
}

#[test]
fn a_shell_is_written_as_its_words_with_quotes_keeping_spaces() {
    assert_eq!(
        commit(
            Setting::Shell,
            "/bin/bash --rcfile \"my rc\"",
            "/bin/zsh -l"
        ),
        Commit::Write(Written::Words(vec![
            "/bin/bash".into(),
            "--rcfile".into(),
            "my rc".into()
        ]))
    );
}

#[test]
fn a_shell_with_an_empty_argument_shows_it_in_quotes_and_writes_nothing_when_unchanged() {
    let config = Config::parse("shell = [\"zsh\", \"-c\", \"\"]\n", Platform::MacOs).unwrap();
    let shown = value(Setting::Shell, &config, &defaults());
    let shown = shown.as_text();
    assert_eq!(commit(Setting::Shell, shown, shown), Commit::Unchanged);
    assert_eq!(shown, "zsh -c \"\"");
    assert_eq!(
        commit(Setting::Shell, "sh \"\" -l", shown),
        Commit::Write(Written::Words(vec![
            "sh".into(),
            String::new(),
            "-l".into()
        ]))
    );
}

#[test]
fn a_text_is_written_as_typed_and_the_config_check_judges_it() {
    assert_eq!(
        commit(Setting::Editor, "", "vim"),
        Commit::Write(Written::Text(String::new()))
    );
    assert_eq!(
        commit(Setting::FontFamily, "Menlo", "SF Mono"),
        Commit::Write(Written::Text("Menlo".into()))
    );
}

#[test]
fn a_problem_of_the_config_file_belongs_to_the_row_of_its_key() {
    let problems = [
        Problem::of_key("grid.columns", "grid.columns must be from 4 to 200, not 2"),
        Problem::of_key(
            "shell",
            "shell: fish is neither a file that can run nor a program on PATH",
        ),
        Problem::of_key("font.size", "font.size must be from 6 to 72, not 100"),
    ];
    assert_eq!(
        problem(Setting::FontSize, &problems),
        Some("font.size must be from 6 to 72, not 100")
    );
    assert_eq!(
        problem(Setting::Shell, &problems),
        Some("shell: fish is neither a file that can run nor a program on PATH")
    );
    assert_eq!(problem(Setting::FontFamily, &problems), None);
    assert_eq!(problem(Setting::Editor, &problems), None);
}

#[test]
fn a_row_takes_its_problem_by_the_key_and_not_by_the_words_of_the_text() {
    let problems = [
        Problem::of_file("editor: a line of the file that names no key"),
        Problem::of_key("shell", "editor and shell can't both be empty"),
    ];
    assert_eq!(problem(Setting::Editor, &problems), None);
    assert_eq!(
        problem(Setting::Shell, &problems),
        Some("editor and shell can't both be empty")
    );
}

#[test]
fn notify_after_seconds_shows_its_seconds_and_writes_a_whole_number() {
    let defaults = defaults();
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        value(Setting::NotifyAfterSeconds, &config, &defaults),
        Value::number("10", true)
    );
    let config = Config::parse("notify-after-seconds = 0\n", Platform::MacOs).unwrap();
    assert_eq!(
        value(Setting::NotifyAfterSeconds, &config, &defaults),
        Value::number("0", false)
    );
    assert_eq!(
        enter(Row::Setting(Setting::NotifyAfterSeconds), &config),
        Step::Edit(Setting::NotifyAfterSeconds)
    );
    assert_eq!(
        commit(Setting::NotifyAfterSeconds, " 30 ", "10"),
        Commit::Write(Written::Integer(30))
    );
    // The config check judges a whole number outside the range, as it judges an edit by hand.
    assert_eq!(
        commit(Setting::NotifyAfterSeconds, "-5", "10"),
        Commit::Write(Written::Integer(-5))
    );
    assert_eq!(
        commit(Setting::NotifyAfterSeconds, "1.5", "10"),
        Commit::Refused("notify-after-seconds must be a whole number, not 1.5".into())
    );
}

/// How many lines `text` takes when it wraps at spaces into lines of `width` characters.
fn wrapped_lines(text: &str, width: usize) -> usize {
    let (lines, _) = text.split(' ').fold((1, 0), |(lines, used), word| {
        let len = word.chars().count();
        match used {
            0 => (lines, len),
            _ if used + 1 + len <= width => (lines, used + 1 + len),
            _ => (lines + 1, len),
        }
    });
    lines
}

#[test]
fn each_explanation_fits_under_its_key_in_the_footers_room() {
    // A monospace glyph is about 0.6 of the font size wide. The scope's width grows with the
    // font size, so the count of characters per line is the same at every size.
    let inner = crate::look::PALETTE_WIDTH - 2. * crate::look::QUERY_PADDING_X;
    let width = (inner / (crate::font_size::DEFAULT * 0.6)) as usize;
    // The key takes the first line of the room.
    let room = crate::look::SETTINGS_EXPLANATION_LINES as usize - 1;
    let explanations = Setting::ALL
        .iter()
        .map(|setting| setting.explanation())
        .chain([OPEN_CONFIG_EXPLANATION]);
    for explanation in explanations {
        assert!(
            wrapped_lines(explanation, width) <= room,
            "{explanation:?} fits in {room} lines of {width} characters"
        );
    }
}

#[test]
fn a_text_wraps_at_the_last_space_that_fits() {
    assert_eq!(wrapped_lines("one two three", 7), 2);
    assert_eq!(wrapped_lines("one two three", 13), 1);
}

#[test]
fn plus_and_minus_step_a_number_by_one() {
    let config = Config::parse("[font]\nsize = 13.5\n", Platform::MacOs).unwrap();
    let write = |setting, written| Step::Write(setting, written);
    assert_eq!(
        act_on(Setting::FontSize, Part::Plus, &config, None),
        write(Setting::FontSize, Written::Float(14.5))
    );
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        act_on(Setting::FontSize, Part::Plus, &config, None),
        write(Setting::FontSize, Written::Integer(13))
    );
    assert_eq!(
        act_on(Setting::FontSize, Part::Minus, &config, None),
        write(Setting::FontSize, Written::Integer(11))
    );
    assert_eq!(
        act_on(Setting::NotifyAfterSeconds, Part::Plus, &config, None),
        write(Setting::NotifyAfterSeconds, Written::Integer(11))
    );
}

#[test]
fn a_step_past_the_end_of_a_numbers_range_writes_nothing() {
    let at = |text: &str| Config::parse(text, Platform::MacOs).unwrap();
    let smallest = at("[font]\nsize = 6\n");
    assert_eq!(
        act_on(Setting::FontSize, Part::Minus, &smallest, None),
        Step::Redraw
    );
    let largest = at("[font]\nsize = 72\n");
    assert_eq!(
        act_on(Setting::FontSize, Part::Plus, &largest, None),
        Step::Redraw
    );
    let off = at("notify-after-seconds = 0\n");
    assert_eq!(
        act_on(Setting::NotifyAfterSeconds, Part::Minus, &off, None),
        Step::Redraw
    );
    let most = at("notify-after-seconds = 86400\n");
    assert_eq!(
        act_on(Setting::NotifyAfterSeconds, Part::Plus, &most, None),
        Step::Redraw
    );
}

#[test]
fn a_click_on_a_choice_writes_it_and_on_the_current_one_nothing() {
    let config = Config::defaults(Platform::MacOs);
    assert_eq!(
        act_on(Setting::ThemeMode, Part::Choice(2), &config, None),
        Step::Write(Setting::ThemeMode, Written::Text("dark".into()))
    );
    assert_eq!(
        act_on(Setting::ThemeMode, Part::Choice(0), &config, None),
        Step::Redraw
    );
}

#[test]
fn plus_on_a_font_size_with_a_decimal_writes_that_decimal_plus_one() {
    let config = Config::parse("[font]\nsize = 12.1\n", Platform::MacOs).unwrap();
    assert_eq!(
        act_on(Setting::FontSize, Part::Plus, &config, None),
        Step::Write(Setting::FontSize, Written::Float(13.1))
    );
}
