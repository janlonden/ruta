//! Tests of the steps of an edit in the scope Settings: what a key, a click and the keyboard
//! leaving a field ask of the scope while a row's field is open.

use super::*;

fn config() -> Config {
    Config::defaults(Platform::MacOs)
}

/// The scope after `input`, with `typed` in the open field, and its answer.
fn answer(scope: SettingsScope, input: Input, typed: &str) -> (SettingsScope, Answer) {
    scope.answer(input, typed, &config(), &defaults())
}

/// The scope after `input`, with `typed` in the open field, while the config file is `text`.
fn answer_with(scope: SettingsScope, input: Input, text: &str) -> (SettingsScope, Answer) {
    let config = Config::parse(text, Platform::MacOs).unwrap();
    scope.answer(input, "", &config, &defaults())
}

/// The scope with the field of the font size open, as Enter on its row opens it.
fn editing_the_font_size() -> SettingsScope {
    let scope = SettingsScope::new(Platform::MacOs).select_next();
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "");
    scope
}

/// Why `scope` didn't write the last text typed into the row of `setting`.
fn refusal(scope: &SettingsScope, setting: Setting) -> Option<&str> {
    scope.problem(setting, None).map(AsRef::as_ref)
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
    let scope = SettingsScope::new(Platform::MacOs).select_next();
    assert_eq!(scope.editing(), None);
    let (scope, opened) = answer(scope, Input::Key(Key::Confirm), "");
    assert_eq!(opened, Answer::of(Step::Edit(Setting::FontSize)));
    assert_eq!(scope.editing(), Some((Setting::FontSize, "12")));

    let (scope, written) = answer(scope, Input::Key(Key::Confirm), "14");
    assert_eq!(written, writes_14_then(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontSize));
}

#[test]
fn escape_closes_a_field_without_a_write_and_a_second_escape_closes_the_palette() {
    let (scope, cancelled) = answer(editing_the_font_size(), Input::Key(Key::Dismiss), "14");
    assert_eq!(cancelled, Answer::of(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontSize));

    let (_, dismissed) = answer(scope, Input::Key(Key::Dismiss), "");
    assert_eq!(dismissed, Answer::of(Step::Dismiss));
}

#[test]
fn escape_drops_a_text_that_the_scope_would_refuse_without_a_problem() {
    let (scope, _) = answer(editing_the_font_size(), Input::Key(Key::Dismiss), "big");
    assert_eq!(refusal(&scope, Setting::FontSize), None);
}

#[test]
fn an_arrow_key_writes_a_field_and_moves_on() {
    let (scope, down) = answer(editing_the_font_size(), Input::Key(Key::Next), "14");
    assert_eq!(down, writes_14_then(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::ThemeMode));

    let (scope, up) = answer(editing_the_font_size(), Input::Key(Key::Previous), "14");
    assert_eq!(up, writes_14_then(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontFamily));
}

#[test]
fn a_click_on_another_row_writes_a_field_selects_the_row_and_acts_on_it() {
    let click = |setting| {
        let input = Input::Click(Row::Setting(setting));
        answer(editing_the_font_size(), input, "14")
    };
    // A switch writes its other value after the field's.
    let (scope, switched) = click(Setting::CheckForUpdates);
    let write = Step::Write(Setting::CheckForUpdates, Written::Bool(false));
    assert_eq!(switched, writes_14_then(write));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::CheckForUpdates));

    // A text row opens its own field.
    let (scope, opened) = click(Setting::Editor);
    assert_eq!(opened, writes_14_then(Step::Edit(Setting::Editor)));
    assert_eq!(scope.editing(), Some((Setting::Editor, "${EDITOR:-vi}")));
    assert_eq!(scope.selected(), Row::Setting(Setting::Editor));

    let (_, themes) = click(Setting::ThemeDark);
    assert_eq!(themes, writes_14_then(Step::ChooseTheme(Appearance::Dark)));
    let (scope, file) = answer(editing_the_font_size(), Input::Click(Row::OpenConfig), "14");
    assert_eq!(file, writes_14_then(Step::OpenConfig));
    assert_eq!(scope.selected(), Row::OpenConfig);
}

#[test]
fn the_keyboard_leaving_a_field_writes_it() {
    let (scope, left) = answer(editing_the_font_size(), Input::Blur, "14");
    assert_eq!(left, writes_14_then(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontSize));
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
        let (scope, refused) = answer(editing_the_font_size(), input, "big");
        assert_eq!(refused.field, None, "{input:?}");
        assert_eq!(
            refusal(&scope, Setting::FontSize),
            Some(problem),
            "{input:?}"
        );
        assert_eq!(refusal(&scope, Setting::Editor), None, "{input:?}");
        assert_ne!(scope.editing().map(|(row, _)| row), Some(Setting::FontSize));
    }

    // The problem stays while the selection moves and while the row is edited again.
    let (scope, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");
    let (scope, _) = answer(scope, Input::Key(Key::Next), "");
    let (scope, _) = answer(scope, Input::Click(Row::Setting(Setting::FontSize)), "");
    assert_eq!(scope.editing(), Some((Setting::FontSize, "12")));
    assert_eq!(refusal(&scope, Setting::FontSize), Some(problem));
    // A write of the field ends it.
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "14");
    assert_eq!(refusal(&scope, Setting::FontSize), None);
}

#[test]
fn a_click_on_a_switch_writes_it_and_keeps_the_problem_of_the_text_it_refuses() {
    let click = Input::Click(Row::Setting(Setting::CheckForUpdates));
    let (scope, switched) = answer(editing_the_font_size(), click, "big");
    let write = Step::Write(Setting::CheckForUpdates, Written::Bool(false));
    assert_eq!(switched, Answer::of(write));
    assert_eq!(
        refusal(&scope, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
}

#[test]
fn a_later_write_of_another_row_keeps_the_problem_of_a_refused_text() {
    let problem = Some("font.size must be a number, not big");
    let (scope, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");

    let switch = Input::Click(Row::Setting(Setting::ThemeMode));
    let (scope, _) = answer(scope, switch, "");
    assert_eq!(refusal(&scope, Setting::FontSize), problem);

    let (scope, _) = answer(scope, Input::Click(Row::Setting(Setting::Editor)), "");
    let (scope, written) = answer(scope, Input::Key(Key::Confirm), "nano");
    let nano = (Setting::Editor, Written::Text("nano".into()));
    assert_eq!(written.field, Some(nano));
    assert_eq!(refusal(&scope, Setting::FontSize), problem);
}

#[test]
fn two_rows_with_a_refused_text_each_show_their_problem_until_their_own_write() {
    let (font_size, notify) = (Setting::FontSize, Setting::NotifyAfterSeconds);
    let click = |setting| Input::Click(Row::Setting(setting));
    let (scope, _) = answer(editing_the_font_size(), click(notify), "big");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "soon");
    let soon = Some("notify-after-seconds must be a whole number, not soon");
    assert_eq!(
        refusal(&scope, font_size),
        Some("font.size must be a number, not big")
    );
    assert_eq!(refusal(&scope, notify), soon);

    // A second refused text of a row replaces the problem of its first.
    let (scope, _) = answer(scope, click(font_size), "");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "huge");
    assert_eq!(
        refusal(&scope, font_size),
        Some("font.size must be a number, not huge")
    );

    let (scope, _) = answer(scope, click(font_size), "");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "14");
    assert_eq!(refusal(&scope, font_size), None);
    assert_eq!(refusal(&scope, notify), soon);
}

#[test]
fn a_field_that_closes_with_the_value_the_row_showed_ends_the_problem_of_its_row() {
    let (scope, _) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "big");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "");
    let (cancelled, _) = answer(scope.clone(), Input::Key(Key::Dismiss), "12");
    assert_eq!(
        refusal(&cancelled, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
    let (confirmed, unchanged) = answer(scope, Input::Key(Key::Confirm), "12");
    assert_eq!(unchanged, Answer::of(Step::Redraw));
    assert_eq!(refusal(&confirmed, Setting::FontSize), None);
}

#[test]
fn a_field_with_the_text_the_row_showed_closes_without_a_write() {
    let (scope, unchanged) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "12");
    assert_eq!(unchanged, Answer::of(Step::Redraw));
    assert_eq!(scope.editing(), None);
}

#[test]
fn a_click_on_the_row_of_the_open_field_writes_it_and_leaves_no_field_open() {
    let click = Input::Click(Row::Setting(Setting::FontSize));
    let (scope, closed) = answer(editing_the_font_size(), click, "14");
    assert_eq!(closed, writes_14_then(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::FontSize));
}

#[test]
fn a_click_on_the_row_of_the_open_field_shows_why_its_text_is_refused_and_leaves_no_field_open() {
    let click = Input::Click(Row::Setting(Setting::FontSize));
    let (scope, closed) = answer(editing_the_font_size(), click, "big");
    assert_eq!(closed, Answer::of(Step::Redraw));
    assert_eq!(scope.editing(), None);
    assert_eq!(
        refusal(&scope, Setting::FontSize),
        Some("font.size must be a number, not big")
    );
}

#[test]
fn the_second_press_of_a_double_click_on_a_text_row_changes_nothing() {
    let row = Row::Setting(Setting::FontSize);
    let (opened, _) = answer(SettingsScope::new(Platform::MacOs), Input::Click(row), "");
    let (scope, again) = answer(opened.clone(), Input::ClickAgain(row), "12");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(scope, opened);
    assert_eq!(scope.editing(), Some((Setting::FontSize, "12")));

    // A double click beside the open field closes it with its first press, and it stays closed.
    let (closed, _) = answer(opened, Input::Click(row), "14");
    let (scope, again) = answer(closed, Input::ClickAgain(row), "");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(scope.editing(), None);
}

#[test]
fn the_second_press_of_a_double_click_on_a_switch_or_a_choice_does_what_the_first_does() {
    for setting in [Setting::CheckForUpdates, Setting::ThemeMode] {
        let row = Row::Setting(setting);
        let first = answer(SettingsScope::new(Platform::MacOs), Input::Click(row), "");
        assert!(matches!(first.1.step, Step::Write(..)));
        let again = answer(first.0.clone(), Input::ClickAgain(row), "");
        assert_eq!(again, first);
    }
}

#[test]
fn the_second_press_of_a_double_click_acts_only_on_the_row_of_the_first() {
    // The problem of "big" pushes the rows down, so the second press lands on the switch above.
    let first = Input::Click(Row::Setting(Setting::OptionAsMeta));
    let (scope, switched) = answer(editing_the_font_size(), first, "big");
    let write = Step::Write(Setting::OptionAsMeta, Written::Bool(true));
    assert_eq!(switched, Answer::of(write));

    let above = Input::ClickAgain(Row::Setting(Setting::ShellIntegration));
    let (after, again) = answer(scope.clone(), above, "");
    assert_eq!(again, Answer::of(Step::Redraw));
    assert_eq!(after, scope);
}

#[test]
fn a_field_leaves_out_the_later_presses_of_the_double_click_that_opened_it() {
    let (first, again) = (false, true);
    let click = Input::Click(Row::Setting(Setting::Editor));
    let (opened, _) = answer(SettingsScope::new(Platform::MacOs), click, "");
    let (scope, takes) = opened.press_in_field(again);
    assert!(!takes, "the second press of the double click");
    let (scope, takes) = scope.press_in_field(again);
    assert!(!takes, "the third press of the triple click");
    let (scope, takes) = scope.press_in_field(first);
    assert!(takes, "a later click");
    let (_, takes) = scope.press_in_field(again);
    assert!(takes, "the second press of a later double click");

    // Enter opened this field, so no click did.
    let (_, takes) = editing_the_font_size().press_in_field(again);
    assert!(takes);
}

/// What the scope draws for the config file `text`. The defaults stay the last good settings
/// when the config check refuses the text.
fn drawn(text: &str) -> Vec<Drawn> {
    match Config::parse(text, Platform::MacOs) {
        Ok(config) => Drawn::all(&config, &[], &defaults()),
        Err(error) => Drawn::all(&config(), &error.problems, &defaults()),
    }
}

/// The scope that refused "big" as the font size and "soon" as the seconds.
fn with_two_refused_texts() -> SettingsScope {
    let notify = Input::Click(Row::Setting(Setting::NotifyAfterSeconds));
    let (scope, _) = answer(editing_the_font_size(), notify, "big");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "soon");
    scope
}

#[test]
fn a_reload_that_changes_a_rows_value_ends_the_problem_of_its_refused_text_only() {
    let before = drawn("");
    // A key that the file sets to its default is a change of the row too, which is no longer dim.
    for text in ["[font]\nsize = 14\n", "[font]\nsize = 12\n"] {
        let scope = with_two_refused_texts().reloaded(&before, &drawn(text));
        assert_eq!(refusal(&scope, Setting::FontSize), None, "{text}");
        assert_eq!(
            refusal(&scope, Setting::NotifyAfterSeconds),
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
        let scope = with_two_refused_texts().reloaded(before, after);
        assert_eq!(refusal(&scope, Setting::FontSize), None);
        assert!(refusal(&scope, Setting::NotifyAfterSeconds).is_some());
    }
}

#[test]
fn a_reload_that_changes_another_row_keeps_the_problems_of_the_refused_texts() {
    let scope = with_two_refused_texts();
    for (before, after) in [
        (drawn(""), drawn("check-for-updates = false\n")),
        (drawn(""), drawn("theme-mode = \"night\"\n")),
        (
            drawn("[font]\nsize = 100\n"),
            drawn("theme-mode = \"night\"\n[font]\nsize = 100\n"),
        ),
    ] {
        assert_ne!(before, after);
        assert_eq!(scope.clone().reloaded(&before, &after), scope);
    }
}

#[test]
fn without_a_field_a_key_and_a_click_do_what_they_do_in_every_list() {
    let scope = SettingsScope::new(Platform::MacOs);
    let (moved, down) = answer(scope.clone(), Input::Key(Key::Next), "");
    assert_eq!(down, Answer::of(Step::Redraw));
    assert_eq!(moved.selected(), Row::Setting(Setting::FontSize));

    let (_, dismissed) = answer(scope.clone(), Input::Key(Key::Dismiss), "");
    assert_eq!(dismissed, Answer::of(Step::Dismiss));

    let click = Input::Click(Row::Setting(Setting::ThemeMode));
    let (clicked, written) = answer(scope.clone(), click, "");
    let light = Step::Write(Setting::ThemeMode, Written::Text("light".into()));
    assert_eq!(written, Answer::of(light));
    assert_eq!(clicked.selected(), Row::Setting(Setting::ThemeMode));

    let (same, left) = answer(scope.clone(), Input::Blur, "");
    assert_eq!(left, Answer::of(Step::Redraw));
    assert_eq!(same, scope);
}

#[test]
fn a_refused_text_shows_in_place_of_the_config_checks_problem_with_the_key() {
    let checked: Arc<str> = "font.size must be from 6 to 72, not 100".into();
    let scope = editing_the_font_size();
    assert_eq!(
        scope.problem(Setting::FontSize, Some(&checked)),
        Some(&checked)
    );
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "big");
    assert_eq!(
        scope
            .problem(Setting::FontSize, Some(&checked))
            .map(AsRef::as_ref),
        Some("font.size must be a number, not big")
    );
    assert_eq!(
        scope.problem(Setting::Editor, Some(&checked)),
        Some(&checked)
    );
}

#[test]
fn a_click_on_a_part_of_a_control_writes_the_open_field_selects_the_row_and_acts_on_the_part() {
    let plus = Input::Part(Setting::NotifyAfterSeconds, Part::Plus);
    let (scope, stepped) = answer(editing_the_font_size(), plus, "14");
    let write = Step::Write(Setting::NotifyAfterSeconds, Written::Integer(11));
    assert_eq!(stepped, writes_14_then(write));
    assert_eq!(scope.editing(), None);
    assert_eq!(scope.selected(), Row::Setting(Setting::NotifyAfterSeconds));
}

#[test]
fn the_second_press_of_a_double_click_on_a_part_acts_only_on_the_row_of_the_first() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let first = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let again = Input::PartAgain(Setting::FontSize, Part::Plus);
    let (_, stepped) = answer(first.0.clone(), again, "");
    let write = Step::Write(Setting::FontSize, Written::Integer(14));
    assert_eq!(stepped, Answer::of(write));

    let elsewhere = Input::PartAgain(Setting::NotifyAfterSeconds, Part::Plus);
    let (after, nothing) = answer(first.0.clone(), elsewhere, "");
    assert_eq!(nothing, Answer::of(Step::Redraw));
    assert_eq!(after, first.0);
}

#[test]
fn quick_clicks_on_plus_or_minus_step_from_the_number_written_last_until_the_reload_shows_it() {
    let written = |answer: Answer| {
        let Step::Write(_, written) = answer.step else {
            panic!("{answer:?} writes nothing");
        };
        written
    };
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let again = Input::PartAgain(Setting::FontSize, Part::Plus);
    let (scope, first) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    assert_eq!(written(first), Written::Integer(13));
    let (scope, second) = answer(scope, again, "");
    assert_eq!(written(second), Written::Integer(14));

    // The reload of the first write shows 13, and the second write is still on its way.
    let scope = scope.reloaded(&drawn(""), &drawn("[font]\nsize = 13\n"));
    let (scope, third) = answer(scope, plus, "");
    assert_eq!(written(third), Written::Integer(15));

    // Once the reload shows the number written last, a step starts from the file again.
    let scope = scope.reloaded(&drawn("[font]\nsize = 13\n"), &drawn("[font]\nsize = 15\n"));
    let minus = Input::Part(Setting::FontSize, Part::Minus);
    let (_, fourth) = answer(scope, minus, "");
    assert_eq!(written(fourth), Written::Integer(11));
}

/// The number that `answer` writes.
fn written_number(answer: &Answer) -> &Written {
    let Step::Write(_, written) = &answer.step else {
        panic!("{answer:?} writes nothing");
    };
    written
}

#[test]
fn a_stepper_steps_from_the_file_again_once_it_shows_a_number_that_no_step_wrote() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let scope = scope.reloaded(&drawn(""), &drawn("[font]\nsize = 20\n"));
    let (_, stepped) = answer_with(scope, plus, "[font]\nsize = 20\n");
    assert_eq!(written_number(&stepped), &Written::Integer(21));
}

#[test]
fn a_reload_that_leaves_the_stepped_setting_as_it_was_keeps_the_number_written_last() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let scope = scope.reloaded(&drawn(""), &drawn("[grid]\ncolumns = 30\n"));
    let (_, stepped) = answer(scope, plus, "");
    assert_eq!(written_number(&stepped), &Written::Integer(14));
}

#[test]
fn a_write_of_the_field_or_a_failed_write_ends_the_steps_from_the_number_written_last() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let (_, stepped) = answer(scope.clone().write_failed(), plus, "");
    assert_eq!(written_number(&stepped), &Written::Integer(13));

    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "");
    assert_eq!(scope.editing(), Some((Setting::FontSize, "12")));
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "20");
    let (_, stepped) = answer_with(scope, plus, "[font]\nsize = 20\n");
    assert_eq!(written_number(&stepped), &Written::Integer(21));
}

#[test]
fn a_stepper_whose_reloads_merge_steps_from_the_file_once_it_shows_the_number_written_last() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let minus = Input::Part(Setting::FontSize, Part::Minus);
    let twelve = drawn("[font]\nsize = 12\n");
    let thirteen = drawn("[font]\nsize = 13\n");

    // Plus writes 13 and minus 12, and one reload sees the file at 12 as before.
    let (scope, _) = answer_with(SettingsScope::new(Platform::MacOs), plus, "");
    let (scope, _) = answer(scope, minus, "");
    let scope = scope.reloaded(&twelve, &twelve);
    // The file changes to 13 by hand.
    let scope = scope.reloaded(&twelve, &thirteen);
    let (_, stepped) = answer_with(scope, plus, "[font]\nsize = 13\n");
    assert_eq!(written_number(&stepped), &Written::Integer(14));

    // Plus, minus and plus write 13, 12 and 13, and one reload sees 13 before a plus writes 14.
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let (scope, _) = answer(scope, minus, "");
    let (scope, _) = answer(scope, plus, "");
    let scope = scope.reloaded(&twelve, &thirteen);
    let (scope, _) = answer_with(scope, plus, "[font]\nsize = 13\n");
    // The file changes to 12 by hand, which no step on its way wrote.
    let scope = scope.reloaded(&thirteen, &twelve);
    let (_, stepped) = answer(scope, plus, "");
    assert_eq!(written_number(&stepped), &Written::Integer(13));
}

/// The second bug review of the omni fixes found that a number the config check refuses, typed
/// into the field, became the stepper's start, so every later step fell out of the range and
/// wrote nothing.
#[test]
fn a_number_out_of_the_steppers_range_typed_into_the_field_leaves_the_stepper_on_the_shown_value() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, written) = answer(editing_the_font_size(), Input::Key(Key::Confirm), "1000");
    assert_eq!(
        written.field,
        Some((Setting::FontSize, Written::Integer(1000)))
    );
    let (_, stepped) = answer(scope, plus, "");
    assert_eq!(written_number(&stepped), &Written::Integer(13));
}

/// The second bug review of the omni fixes found that a number written from another row's field
/// threw away the steps of the font size still on their way.
#[test]
fn a_number_written_from_another_rows_field_keeps_the_steps_on_their_way() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let notify = Row::Setting(Setting::NotifyAfterSeconds);
    let (scope, opened) = answer(scope, Input::Click(notify), "");
    assert_eq!(opened.step, Step::Edit(Setting::NotifyAfterSeconds));
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "5");
    let (_, stepped) = answer(scope, plus, "");
    assert_eq!(written_number(&stepped), &Written::Integer(14));
}

/// The second bug review of the omni fixes found that the reload of a step written before the
/// field's number ended the steps, so the next step started from the step's number and wrote
/// over the typed one.
#[test]
fn the_reload_of_a_step_written_before_the_fields_number_keeps_the_fields_number() {
    let plus = Input::Part(Setting::FontSize, Part::Plus);
    let (scope, _) = answer(SettingsScope::new(Platform::MacOs), plus, "");
    let (scope, _) = answer(scope, Input::Click(Row::Setting(Setting::FontSize)), "");
    let (scope, _) = answer(scope, Input::Key(Key::Confirm), "20");
    let scope = scope.reloaded(&drawn(""), &drawn("[font]\nsize = 13\n"));
    let (_, stepped) = answer_with(scope, plus, "[font]\nsize = 13\n");
    assert_eq!(written_number(&stepped), &Written::Integer(21));
}
