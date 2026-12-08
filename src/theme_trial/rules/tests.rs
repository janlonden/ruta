//! Tests of when the theme on trial shows and when it ends.

use super::*;

/// The windows of the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    A,
    B,
}

type Trial = ThemeTrial<Window>;

/// The trial after `changes` from none.
fn run(changes: Vec<Change<Window>>) -> Trial {
    changes.into_iter().fold(Trial::default(), Trial::apply)
}

/// "Choose theme" in `owner` selects the dark theme.
fn select_dark(owner: Window) -> Change<Window> {
    Change::Select {
        owner,
        appearance: Appearance::Dark,
        theme: Theme::dark(),
    }
}

/// Enter keeps the light theme.
fn keep_light() -> Change<Window> {
    Change::Keep {
        appearance: Appearance::Light,
        theme: Theme::light(),
    }
}

/// The theme that shows, or `None` when the config file's shows.
fn shown(trial: &Trial) -> Option<(Appearance, Theme)> {
    trial
        .shown()
        .map(|(appearance, theme)| (appearance, theme.clone()))
}

#[test]
fn enter_then_the_close_of_choose_theme_keeps_the_kept_theme_until_the_config_file_is_read() {
    let kept = run(vec![
        select_dark(Window::A),
        keep_light(),
        Change::PickerClosed(Window::A),
    ]);
    assert_eq!(shown(&kept), Some((Appearance::Light, Theme::light())));
    assert_eq!(kept.apply(Change::ConfigRead).shown(), None);
}

#[test]
fn the_close_of_choose_theme_before_enter_keeps_the_kept_theme_too() {
    let kept = run(vec![
        select_dark(Window::A),
        Change::PickerClosed(Window::A),
        keep_light(),
    ]);
    assert_eq!(shown(&kept), Some((Appearance::Light, Theme::light())));
}

#[test]
fn the_close_of_choose_theme_in_another_window_leaves_the_selected_theme() {
    let after = run(vec![
        select_dark(Window::A),
        Change::PickerClosed(Window::B),
    ]);
    assert_eq!(shown(&after), Some((Appearance::Dark, Theme::dark())));
    assert_eq!(after.apply(Change::PickerClosed(Window::A)).shown(), None);
}

#[test]
fn the_window_that_selected_the_theme_going_away_ends_it() {
    let after = run(vec![select_dark(Window::A), Change::WindowGone(Window::B)]);
    assert_eq!(shown(&after), Some((Appearance::Dark, Theme::dark())));
    assert_eq!(after.apply(Change::WindowGone(Window::A)).shown(), None);
}

#[test]
fn a_failed_write_of_the_config_file_ends_a_kept_theme() {
    let kept = run(vec![keep_light()]);
    assert_eq!(kept.apply(Change::WriteFailed).shown(), None);
}

#[test]
fn a_kept_theme_shows_until_the_config_file_is_read_when_its_window_goes_away() {
    let kept = run(vec![
        select_dark(Window::A),
        keep_light(),
        Change::WindowGone(Window::A),
    ]);
    assert_eq!(shown(&kept), Some((Appearance::Light, Theme::light())));
}

#[test]
fn reading_the_config_file_leaves_the_selected_theme_of_an_open_choose_theme() {
    let selected = run(vec![select_dark(Window::A), Change::ConfigRead]);
    assert_eq!(shown(&selected), Some((Appearance::Dark, Theme::dark())));
}
