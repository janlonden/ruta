//! The lengths of the boxes that are not the Command palette, from `docs/design.md`, sections
//! "Look", "Welcome" and "Mouse": the Welcome, the context menu, the confirmation that Ruta
//! draws on Linux, the problems box and the rename field, at font size 12 and 16. A box has its
//! rows 4 inside its edges, and its text starts 12 inside.

use gpui::{Bounds, TestAppContext};

use super::menu::right_click;
use super::*;

/// The font sizes that each test checks: the default and a larger one, where the heights grow.
const SIZES: [f32; 2] = [12., 16.];

/// How far a box's rows lie inside its edges.
const ROW_INSET: f32 = 4.;
/// How far a box's text starts inside its edges.
const TEXT_INSET: f32 = 12.;

fn set_font_size(font_size: f32, cx: &mut VisualTestContext) {
    change_config(&format!("[font]\nsize = {font_size}"), cx);
}

fn assert_near(actual: Pixels, wanted: f32, what: &str) {
    let actual = f32::from(actual);
    assert!(
        (actual - wanted).abs() < 0.01,
        "{what} is {actual}, not {wanted}"
    );
}

/// Checks that the row of `selector` lies `ROW_INSET` inside the left and right edges of
/// `outer`.
fn assert_row_inside(
    outer: Bounds<Pixels>,
    selector: &'static str,
    at: &str,
    cx: &mut VisualTestContext,
) {
    let row = bounds(selector, cx);
    assert_near(
        row.left() - outer.left(),
        ROW_INSET,
        &format!("{selector} from the left {at}"),
    );
    assert_near(
        outer.right() - row.right(),
        ROW_INSET,
        &format!("{selector} from the right {at}"),
    );
}

/// Checks that the text of `selector` starts `TEXT_INSET` inside the left edge of `outer`.
fn assert_text_starts(
    outer: Bounds<Pixels>,
    selector: &'static str,
    at: &str,
    cx: &mut VisualTestContext,
) {
    let text = bounds(selector, cx);
    assert_near(
        text.left() - outer.left(),
        TEXT_INSET,
        &format!("{selector} {at}"),
    );
}

#[gpui::test]
fn the_welcomes_rows_lie_4_inside_it_and_its_text_starts_12_inside(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("other-boxes-welcome"), cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        let at = format!("at size {font_size}");
        let welcome = bounds("welcome-box", &mut cx);
        let heading = bounds("welcome-heading", &mut cx);
        assert_near(
            heading.top() - welcome.top(),
            TEXT_INSET,
            &format!("the heading's top {at}"),
        );
        assert_text_starts(welcome, "welcome-heading", &at, &mut cx);
        for (row, text) in [
            ("welcome-key-0", "welcome-key-label-0"),
            ("welcome-action-0", "welcome-action-label-0"),
            ("welcome-note", "welcome-note-text"),
        ] {
            assert_row_inside(welcome, row, &at, &mut cx);
            assert_text_starts(welcome, text, &at, &mut cx);
        }
        let keys = bounds("welcome-keys-0", &mut cx);
        assert_near(
            welcome.right() - keys.right(),
            TEXT_INSET,
            &format!("the keys' end {at}"),
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_context_menus_rows_lie_4_inside_it_and_their_text_starts_12_inside(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("other-boxes-menu"), cx);
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        right_click(title_bounds(id, &mut cx).center(), &mut cx);
        let at = format!("at size {font_size}");
        let menu = bounds("menu", &mut cx);
        assert_near(
            bounds("menu-item-0", &mut cx).top() - menu.top(),
            ROW_INSET,
            &format!("the first row's top {at}"),
        );
        assert_row_inside(menu, "menu-item-0", &at, &mut cx);
        assert_text_starts(menu, "menu-item-label-0", &at, &mut cx);
        press("escape", &mut cx);
    }
}

/// Shows "About Ruta" as Ruta draws it on Linux, from the palette.
fn show_about(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("about", cx);
}

#[gpui::test]
fn a_confirmations_text_starts_12_inside_it_and_its_answers_lie_4_inside(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("other-boxes-confirmation"), cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        show_about(&mut cx);
        let at = format!("at size {font_size}");
        let confirmation = bounds("confirmation-box", &mut cx);
        let message = bounds("confirmation-message", &mut cx);
        assert_near(
            message.top() - confirmation.top(),
            TEXT_INSET,
            &format!("the message's top {at}"),
        );
        assert_text_starts(confirmation, "confirmation-message", &at, &mut cx);
        assert_text_starts(confirmation, "confirmation-detail", &at, &mut cx);
        let answer = bounds("answer-0", &mut cx);
        assert_near(
            confirmation.right() - answer.right(),
            ROW_INSET,
            &format!("the answer's right {at}"),
        );
        assert_near(
            confirmation.bottom() - answer.bottom(),
            ROW_INSET,
            &format!("the answer's bottom {at}"),
        );
        let label = bounds("answer-label-0", &mut cx);
        assert_near(
            confirmation.right() - label.right(),
            TEXT_INSET,
            &format!("the answer's text {at}"),
        );
        press("escape", &mut cx);
    }
}

/// Checks that the row of `selector` is a control high, as the system's heights have a
/// control and a palette's row and these rows are like a sidebar entry and a button.
fn assert_control_high(selector: &'static str, at: &str, cx: &mut VisualTestContext) {
    let control = cx.update(|_, cx| look::control_height(cx));
    assert_near(
        bounds(selector, cx).size.height,
        control,
        &format!("{selector}'s height {at}"),
    );
}

#[gpui::test]
fn the_rows_of_the_context_menu_the_welcome_and_a_confirmation_are_a_control_high(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("other-boxes-row-height"), cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = format!("at size {font_size}");
        right_click(title_bounds(id, &mut cx).center(), &mut cx);
        assert_control_high("menu-item-0", &at, &mut cx);
        press("escape", &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_control_high("welcome-key-0", &at, &mut cx);
        assert_control_high("welcome-action-0", &at, &mut cx);
        press("escape", &mut cx);
        show_about(&mut cx);
        assert_control_high("answer-0", &at, &mut cx);
        press("escape", &mut cx);
    }
}

/// The review's case: a window at its least height with a large font, where the box no longer
/// fits under its place under the Toolbar.
#[gpui::test]
fn a_confirmation_in_a_short_window_keeps_its_answers_inside_the_window(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("other-boxes-short"), cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    cx.simulate_resize(size(px(1100.), px(look::MIN_WINDOW_HEIGHT)));
    set_font_size(24., &mut cx);
    show_about(&mut cx);
    let height = cx.update(|window, _| window.viewport_size().height);
    let confirmation = bounds("confirmation-box", &mut cx);
    let answer = bounds("answer-0", &mut cx);
    assert!(
        answer.bottom() <= height,
        "the answer {answer:?} ends under the window's bottom edge at {height:?}"
    );
    assert!(
        confirmation.bottom() <= height - px(look::SHEET_MARGIN),
        "the box {confirmation:?} ends less than the sheet's margin over the window's bottom \
         edge at {height:?}"
    );
    assert_near(
        confirmation.bottom() - answer.bottom(),
        ROW_INSET,
        "the answer's bottom",
    );
    let message = bounds("confirmation-message", &mut cx);
    assert!(
        message.top() > confirmation.top() && message.top() < answer.top(),
        "the message {message:?} starts in the box {confirmation:?} over the answer {answer:?}"
    );
}

#[gpui::test]
fn the_problems_box_ends_where_the_terminals_end_and_its_text_starts_12_inside(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("other-boxes-problems"), cx);
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        // A problem keeps the last good settings, so the font size stays.
        change_config("[grid]\ncolumns = 2\n", &mut cx);
        assert_eq!(problems(&window, &mut cx).len(), 1, "at size {font_size}");
        assert_eq!(cx.update(|_, cx| look::font_size(cx)), font_size);
        let at = format!("at size {font_size}");
        let terminal = bounds(format!("terminal-{}: focused", id.0).leak(), &mut cx);
        let box_ = bounds("problems", &mut cx);
        assert_eq!(box_.left(), terminal.left(), "the left edge {at}");
        assert_eq!(box_.right(), terminal.right(), "the right edge {at}");
        assert_eq!(box_.bottom(), terminal.bottom(), "the bottom edge {at}");
        let heading = bounds("problems-line-0", &mut cx);
        assert_near(
            heading.top() - box_.top(),
            TEXT_INSET,
            &format!("the heading's top {at}"),
        );
        assert_text_starts(box_, "problems-line-0", &at, &mut cx);
    }
}

#[gpui::test]
fn the_rename_fields_text_starts_where_the_titles_text_starts(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("other-boxes-rename"), cx);
    let id = focused(&window, &mut cx);
    let title = format!("title-text-{}: focused", id.0).leak();
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let text = bounds(title, &mut cx).left();
        cx.dispatch_action(crate::actions::RenameTerminal);
        assert_eq!(
            bounds("rename-field", &mut cx).left(),
            text,
            "at size {font_size}"
        );
        press("escape", &mut cx);
    }
}
