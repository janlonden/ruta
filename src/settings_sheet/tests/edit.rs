//! Tests of the steps of an edit in the settings sheet: what a key, a click and the keyboard
//! leaving a field ask of the sheet while a row's field is open.

use super::*;

fn config() -> Config {
    Config::defaults(Platform::MacOs)
}

/// The sheet after `input`, with `typed` in the open field, and its answer.
fn answer(sheet: Sheet, input: Input, typed: &str) -> (Sheet, Answer) {
    sheet.answer(input, typed, &config(), &defaults())
}

/// The sheet with the field of the font size open, as Enter on its row opens it.
fn editing_the_font_size() -> Sheet {
    let sheet = Sheet::new(Platform::MacOs).select_next();
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "");
    sheet
}

/// Why `sheet` didn't write the last text typed into the row of `setting`.
fn refusal(sheet: &Sheet, setting: Setting) -> Option<&str> {
    sheet.problem(setting, None).map(AsRef::as_ref)
}

/// An answer that writes the font size 14 from the field that closed, and then asks `step`.
fn writes_14_then(step: Step) -> Answer {
    Answer {
        field: Some((Setting::FontSize, Written::Integer(14))),
        step,
    }
}

#[test]
fn enter_opens_a_field_with_the_rows_value_and_enter_writes_its_text() {
    let sheet = Sheet::new(Platform::MacOs).select_next();
    assert_eq!(sheet.editing(), None);
    let (sheet, opened) = answer(sheet, Input::Key(Key::Confirm), "");
    assert_eq!(opened, Answer::of(Step::Edit(Setting::FontSize)));
    assert_eq!(sheet.editing(), Some((Setting::FontSize, "12")));

    let (sheet, written) = answer(sheet, Input::Key(Key::Confirm), "14");
    assert_eq!(written, writes_14_then(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::FontSize));
}

#[test]
fn escape_closes_a_field_without_a_write_and_a_second_escape_closes_the_sheet() {
    let (sheet, cancelled) = answer(editing_the_font_size(), Input::Key(Key::Dismiss), "14");
    assert_eq!(cancelled, Answer::of(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::FontSize));

    let (_, dismissed) = answer(sheet, Input::Key(Key::Dismiss), "");
    assert_eq!(dismissed, Answer::of(Step::Dismiss));
}

#[test]
fn escape_drops_a_text_that_the_sheet_would_refuse_without_a_problem() {
    let (sheet, _) = answer(editing_the_font_size(), Input::Key(Key::Dismiss), "big");
    assert_eq!(refusal(&sheet, Setting::FontSize), None);
}

#[test]
fn an_arrow_key_writes_a_field_and_moves_on() {
    let (sheet, down) = answer(editing_the_font_size(), Input::Key(Key::Next), "14");
    assert_eq!(down, writes_14_then(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::ThemeMode));

    let (sheet, up) = answer(editing_the_font_size(), Input::Key(Key::Previous), "14");
    assert_eq!(up, writes_14_then(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::FontFamily));
}

#[test]
fn a_click_on_another_row_writes_a_field_selects_the_row_and_acts_on_it() {
    let click = |setting| {
        let input = Input::Click(Row::Setting(setting));
        answer(editing_the_font_size(), input, "14")
    };
    // A switch writes its other value after the field's.
    let (sheet, switched) = click(Setting::CheckForUpdates);
    let write = Step::Write(Setting::CheckForUpdates, Written::Bool(false));
    assert_eq!(switched, writes_14_then(write));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::CheckForUpdates));

    // A text row opens its own field.
    let (sheet, opened) = click(Setting::Editor);
    assert_eq!(opened, writes_14_then(Step::Edit(Setting::Editor)));
    assert_eq!(sheet.editing(), Some((Setting::Editor, "${EDITOR:-vi}")));
    assert_eq!(sheet.selected(), Row::Setting(Setting::Editor));

    let (_, themes) = click(Setting::ThemeDark);
    assert_eq!(themes, writes_14_then(Step::ChooseTheme(Appearance::Dark)));
    let (sheet, file) = answer(editing_the_font_size(), Input::Click(Row::OpenConfig), "14");
    assert_eq!(file, writes_14_then(Step::OpenConfig));
    assert_eq!(sheet.selected(), Row::OpenConfig);
}

#[test]
fn the_keyboard_leaving_a_field_writes_it() {
    let (sheet, left) = answer(editing_the_font_size(), Input::Blur, "14");
    assert_eq!(left, writes_14_then(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::FontSize));
}

#[test]
fn a_refused_text_closes_the_field_without_a_write_and_is_the_rows_problem_until_its_write() {
    let problem = "font.size must be a number, not big";
    for input in [
        Input::Key(Key::Confirm),
        Input::Key(Key::Next),
        Input::Blur,
        Input::Click(Row::Setting(Setting::Editor)),
    ] {
        let (sheet, refused) = answer(editing_the_font_size(), input, "big");
        assert_eq!(refused.field, None, "{input:?}");
        assert_eq!(
            refusal(&sheet, Setting::FontSize),
            Some(problem),
            "{input:?}"
        );
        assert_eq!(refusal(&sheet, Setting::Editor), None, "{input:?}");
        assert_ne!(sheet.editing().map(|(row, _)| row), Some(Setting::FontSize));
    }

    // The problem stays while the selection moves and while the row is edited again.
    let (sheet, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");
    let (sheet, _) = answer(sheet, Input::Key(Key::Next), "");
    let (sheet, _) = answer(sheet, Input::Click(Row::Setting(Setting::FontSize)), "");
    assert_eq!(sheet.editing(), Some((Setting::FontSize, "12")));
    assert_eq!(refusal(&sheet, Setting::FontSize), Some(problem));
    // A write of the field ends it.
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "14");
    assert_eq!(refusal(&sheet, Setting::FontSize), None);
}

#[test]
fn a_click_on_a_switch_writes_it_and_keeps_the_problem_of_the_text_it_refuses() {
    let click = Input::Click(Row::Setting(Setting::CheckForUpdates));
    let (sheet, switched) = answer(editing_the_font_size(), click, "big");
    let write = Step::Write(Setting::CheckForUpdates, Written::Bool(false));
    assert_eq!(switched, Answer::of(write));
    assert_eq!(
        refusal(&sheet, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
}

#[test]
fn a_later_write_of_another_row_keeps_the_problem_of_a_refused_text() {
    let problem = Some("font.size must be a number, not big");
    let (sheet, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");

    let switch = Input::Click(Row::Setting(Setting::ThemeMode));
    let (sheet, _) = answer(sheet, switch, "");
    assert_eq!(refusal(&sheet, Setting::FontSize), problem);

    let (sheet, _) = answer(sheet, Input::Click(Row::Setting(Setting::Editor)), "");
    let (sheet, written) = answer(sheet, Input::Key(Key::Confirm), "nano");
    let nano = (Setting::Editor, Written::Text("nano".into()));
    assert_eq!(written.field, Some(nano));
    assert_eq!(refusal(&sheet, Setting::FontSize), problem);
}

#[test]
fn two_rows_with_a_refused_text_each_show_their_problem_until_their_own_write() {
    let (font_size, notify) = (Setting::FontSize, Setting::NotifyAfterSeconds);
    let click = |setting| Input::Click(Row::Setting(setting));
    let (sheet, _) = answer(editing_the_font_size(), click(notify), "big");
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "soon");
    let soon = Some("notify-after-seconds must be a whole number, not soon");
    assert_eq!(
        refusal(&sheet, font_size),
        Some("font.size must be a number, not big")
    );
    assert_eq!(refusal(&sheet, notify), soon);

    // A second refused text of a row replaces the problem of its first.
    let (sheet, _) = answer(sheet, click(font_size), "");
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "huge");
    assert_eq!(
        refusal(&sheet, font_size),
        Some("font.size must be a number, not huge")
    );

    let (sheet, _) = answer(sheet, click(font_size), "");
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "14");
    assert_eq!(refusal(&sheet, font_size), None);
    assert_eq!(refusal(&sheet, notify), soon);
}

#[test]
fn a_field_that_closes_with_the_value_the_row_showed_ends_the_problem_of_its_row() {
    let (sheet, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "");
    let (cancelled, _) = answer(sheet.clone(), Input::Key(Key::Dismiss), "12");
    assert_eq!(
        refusal(&cancelled, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
    let (confirmed, unchanged) = answer(sheet, Input::Key(Key::Confirm), "12");
    assert_eq!(unchanged, Answer::of(Step::Redraw));
    assert_eq!(refusal(&confirmed, Setting::FontSize), None);
}

#[test]
fn a_field_with_the_text_the_row_showed_closes_without_a_write() {
    let (sheet, unchanged) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "12");
    assert_eq!(unchanged, Answer::of(Step::Redraw));
    assert_eq!(sheet.editing(), None);
}

#[test]
fn a_click_on_the_row_of_the_open_field_writes_it_and_leaves_no_field_open() {
    let click = Input::Click(Row::Setting(Setting::FontSize));
    let (sheet, closed) = answer(editing_the_font_size(), click, "14");
    assert_eq!(closed, writes_14_then(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(sheet.selected(), Row::Setting(Setting::FontSize));
}

#[test]
fn a_click_on_the_row_of_the_open_field_shows_why_its_text_is_refused_and_leaves_no_field_open() {
    let click = Input::Click(Row::Setting(Setting::FontSize));
    let (sheet, closed) = answer(editing_the_font_size(), click, "big");
    assert_eq!(closed, Answer::of(Step::Redraw));
    assert_eq!(sheet.editing(), None);
    assert_eq!(
        refusal(&sheet, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
}

#[test]
fn the_second_press_of_a_double_click_on_a_text_row_changes_nothing() {
    let row = Row::Setting(Setting::FontSize);
    let (opened, _) = answer(Sheet::new(Platform::MacOs), Input::Click(row), "");
    let (sheet, again) = answer(opened.clone(), Input::ClickAgain(row), "12");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(sheet, opened);
    assert_eq!(sheet.editing(), Some((Setting::FontSize, "12")));

    // A double click beside the open field closes it with its first press, and it stays closed.
    let (closed, _) = answer(opened, Input::Click(row), "14");
    let (sheet, again) = answer(closed, Input::ClickAgain(row), "");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(sheet.editing(), None);
}

#[test]
fn the_second_press_of_a_double_click_on_a_switch_or_a_choice_does_what_the_first_does() {
    for setting in [Setting::CheckForUpdates, Setting::ThemeMode] {
        let row = Row::Setting(setting);
        let first = answer(Sheet::new(Platform::MacOs), Input::Click(row), "");
        assert!(matches!(first.1.step, Step::Write(..)));
        let again = answer(first.0.clone(), Input::ClickAgain(row), "");
        assert_eq!(again, first);
    }
}

#[test]
fn the_second_press_of_a_double_click_acts_only_on_the_row_of_the_first() {
    // The problem of "big" pushes the rows down, so the second press lands on the switch above.
    let first = Input::Click(Row::Setting(Setting::OptionAsMeta));
    let (sheet, switched) = answer(editing_the_font_size(), first, "big");
    let write = Step::Write(Setting::OptionAsMeta, Written::Bool(true));
    assert_eq!(switched, Answer::of(write));

    let above = Input::ClickAgain(Row::Setting(Setting::ShellIntegration));
    let (after, again) = answer(sheet.clone(), above, "");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(after, sheet);
}

#[test]
fn a_field_leaves_out_the_later_presses_of_the_double_click_that_opened_it() {
    let (first, again) = (false, true);
    let click = Input::Click(Row::Setting(Setting::Editor));
    let (opened, _) = answer(Sheet::new(Platform::MacOs), click, "");
    let (sheet, takes) = opened.press_in_field(again);
    assert!(!takes, "the second press of the double click");
    let (sheet, takes) = sheet.press_in_field(again);
    assert!(!takes, "the third press of the triple click");
    let (sheet, takes) = sheet.press_in_field(first);
    assert!(takes, "a later click");
    let (_, takes) = sheet.press_in_field(again);
    assert!(takes, "the second press of a later double click");

    // Enter opened this field, so no click did.
    let (_, takes) = editing_the_font_size().press_in_field(again);
    assert!(takes);
}

/// What the sheet draws for the config file `text`. The defaults stay the last good settings
/// when the config check refuses the text.
fn drawn(text: &str) -> Vec<Drawn> {
    match Config::parse(text, Platform::MacOs) {
        Ok(config) => Drawn::all(&config, &[], &defaults()),
        Err(error) => Drawn::all(&config(), &error.problems, &defaults()),
    }
}

/// The sheet that refused "big" as the font size and "soon" as the seconds.
fn with_two_refused_texts() -> Sheet {
    let notify = Input::Click(Row::Setting(Setting::NotifyAfterSeconds));
    let (sheet, _) = answer(editing_the_font_size(), notify, "big");
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "soon");
    sheet
}

#[test]
fn a_reload_that_changes_a_rows_value_ends_the_problem_of_its_refused_text_only() {
    let before = drawn("");
    // A key that the file sets to its default is a change of the row too, which is no longer dim.
    for text in ["[font]\nsize = 14\n", "[font]\nsize = 12\n"] {
        let sheet = with_two_refused_texts().reloaded(&before, &drawn(text));
        assert_eq!(refusal(&sheet, Setting::FontSize), None, "{text}");
        assert_eq!(
            refusal(&sheet, Setting::NotifyAfterSeconds),
            Some("notify-after-seconds must be a whole number, not soon"),
            "{text}"
        );
    }
}

#[test]
fn a_reload_that_changes_the_config_checks_problem_of_a_row_ends_the_problem_of_its_refused_text() {
    let (good, hundred, two_hundred) = (
        drawn(""),
        drawn("[font]\nsize = 100\n"),
        drawn("[font]\nsize = 200\n"),
    );
    for (before, after) in [
        (&good, &hundred),
        (&hundred, &two_hundred),
        (&hundred, &good),
    ] {
        let sheet = with_two_refused_texts().reloaded(before, after);
        assert_eq!(refusal(&sheet, Setting::FontSize), None);
        assert!(refusal(&sheet, Setting::NotifyAfterSeconds).is_some());
    }
}

#[test]
fn a_reload_that_changes_another_row_keeps_the_problems_of_the_refused_texts() {
    let sheet = with_two_refused_texts();
    for (before, after) in [
        (drawn(""), drawn("check-for-updates = false\n")),
        (drawn(""), drawn("theme-mode = \"night\"\n")),
        (
            drawn("[font]\nsize = 100\n"),
            drawn("theme-mode = \"night\"\n[font]\nsize = 100\n"),
        ),
    ] {
        assert_ne!(before, after);
        assert_eq!(sheet.clone().reloaded(&before, &after), sheet);
    }
}

#[test]
fn without_a_field_a_key_and_a_click_do_what_they_do_in_every_list() {
    let sheet = Sheet::new(Platform::MacOs);
    let (moved, down) = answer(sheet.clone(), Input::Key(Key::Next), "");
    assert_eq!(down, Answer::of(Step::Redraw));
    assert_eq!(moved.selected(), Row::Setting(Setting::FontSize));

    let (_, dismissed) = answer(sheet.clone(), Input::Key(Key::Dismiss), "");
    assert_eq!(dismissed, Answer::of(Step::Dismiss));

    let click = Input::Click(Row::Setting(Setting::ThemeMode));
    let (clicked, written) = answer(sheet.clone(), click, "");
    let light = Step::Write(Setting::ThemeMode, Written::Text("light".into()));
    assert_eq!(written, Answer::of(light));
    assert_eq!(clicked.selected(), Row::Setting(Setting::ThemeMode));

    let (same, left) = answer(sheet.clone(), Input::Blur, "");
    assert_eq!(left, Answer::of(Step::Redraw));
    assert_eq!(same, sheet);
}

#[test]
fn a_refused_text_shows_in_place_of_the_config_checks_problem_with_the_key() {
    let checked: Arc<str> = "font.size must be from 6 to 72, not 100".into();
    let sheet = editing_the_font_size();
    assert_eq!(
        sheet.problem(Setting::FontSize, Some(&checked)),
        Some(&checked)
    );
    let (sheet, _) = answer(sheet, Input::Key(Key::Confirm), "big");
    assert_eq!(
        sheet
            .problem(Setting::FontSize, Some(&checked))
            .map(AsRef::as_ref),
        Some("font.size must be a number, not big")
    );
    assert_eq!(
        sheet.problem(Setting::Editor, Some(&checked)),
        Some(&checked)
    );
}
