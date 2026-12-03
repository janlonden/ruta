//! The task list items of Rendered Markdown, whose checkbox Ruta draws (`docs/design.md`,
//! Look).

use gpui::{Modifiers, MouseButton};

use super::super::toolbar::app_with_real_text;
use super::*;
use crate::colors::{Theme, mix};
use crate::look::INLINE_CODE_MIX;

/// The sheet in the window of `rendered_shot`, 900 pixels wide: from its left edge to the
/// window's right edge, and from under its title row to above its row of actions.
const SHEET: (Range<f32>, Range<f32>) = (288.0..900.0, 113.0..520.0);

/// Switches the screenshot window to dark mode and captures it.
fn dark_shot(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    name: &str,
) -> RgbaImage {
    cx.update_window(window.into(), |_, _, cx| {
        crate::look::follow_appearance(gpui::WindowAppearance::Dark, cx);
        cx.refresh_windows();
    })
    .unwrap();
    repaint(cx, window);
    let image = screenshot(cx, window);
    dump(&image, name);
    image
}

#[test]
fn no_pixel_of_a_done_tasks_checkbox_has_the_accent_in_light_and_in_dark_mode() {
    let (mut cx, window, light) = rendered_shot("shot-markdown-task", "- [x] Done\n", 900.);
    let dark = dark_shot(&mut cx, window, "shot-markdown-task-dark");
    let (xs, ys) = SHEET;
    for (image, theme) in [(&light, Theme::light()), (&dark, Theme::dark())] {
        assert!(!area_has(image, xs.clone(), ys.clone(), is(theme.accent)));
        // The checkbox is the first thing on the first line, 24 pixels inside the sheet.
        let not_sheet = |pixel: Rgb| pixel != theme.terminal_background;
        let (box_xs, _) = extent_where(image, xs.clone(), ys.clone(), not_sheet);
        assert_eq!(box_xs.start as f32 / SCALE, 312.);
    }
}

/// Tasks in the shapes that `docs/design.md` names: open and done, nested, and with bold
/// text, inline code and a link, beside a paragraph and a plain list.
const TASKS: &str = "Tasks for the week:

- [x] Ship the **sheet** with `cargo test` green
- [ ] Read the [design](design.md) once more
- [ ] Ask Jan about the checkbox
  - [x] Take a screenshot
  - [ ] Wait for the answer

A plain list:

- One
- Two
";

#[test]
fn the_checkboxes_of_a_task_list_have_the_dim_text_color_in_light_and_in_dark_mode() {
    let (mut cx, window, light) = rendered_shot("shot-markdown-tasks", TASKS, 900.);
    let dark = dark_shot(&mut cx, window, "shot-markdown-tasks-dark");
    // The column of the checkboxes of the outer list.
    let (xs, ys) = (312.0..324.0, SHEET.1);
    for (image, theme) in [(&light, Theme::light()), (&dark, Theme::dark())] {
        assert!(area_has(
            image,
            xs.clone(),
            ys.clone(),
            near(crate::look::hsla(theme.dim).into())
        ));
        assert!(!area_has(image, xs.clone(), ys.clone(), is(theme.accent)));
    }
}

/// Clicks the left button at `at`.
fn click_at(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[test]
fn a_task_shows_its_bold_text_inline_code_and_link_and_a_click_on_the_link_follows_it() {
    let mut app = app_with_real_text();
    let repo = testing::repo(
        "markdown-task-link",
        &[
            ("a.md", "- [ ] [Guide](b.md) with **bold** and `code`\n"),
            ("b.md", "# Guide\n"),
        ],
    );
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md", "b.md"], &mut cx);
    assert_eq!(
        rendered_text(&window, &mut cx).as_deref(),
        Some("Guide with bold and code\n")
    );
    // The link starts the item's text, right of the checkbox.
    let checkbox = cx.debug_bounds("task Guide with bold and code").unwrap();
    let gap = px(crate::look::TASK_BOX_GAP);
    click_at(
        point(checkbox.right() + gap + px(2.), checkbox.center().y),
        &mut cx,
    );
    wait_for("the guide is rendered", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("Guide\n")
    });
}

#[test]
fn a_task_draws_its_bold_text_inline_code_and_link() {
    let (_cx, _window, image) = rendered_shot(
        "shot-markdown-task-inline",
        "- [ ] MMMMMMMM\n- [ ] **MMMMMMMM**\n- [ ] [link](b.md) and `code`\n",
        900.,
    );
    let theme = Theme::light();
    let (xs, _) = SHEET;
    let lines = [116.0..131.0, 141.0..156.0, 167.0..182.0];
    let width = |ys: &Range<f32>| {
        let (ink, _) = extent_where(&image, xs.clone(), ys.clone(), dark);
        ink.end - ink.start
    };
    // The same letters are wider in bold.
    assert!(width(&lines[1]) > width(&lines[0]));
    let code = mix(theme.foreground, theme.terminal_background, INLINE_CODE_MIX);
    for color in [theme.accent, code] {
        assert!(area_has(
            &image,
            xs.clone(),
            lines[2].clone(),
            near(crate::look::hsla(color).into())
        ));
    }
}

#[test]
fn a_click_on_a_checkbox_changes_neither_the_file_nor_what_the_preview_shows() {
    let mut app = app_with_real_text();
    let text = "- [ ] Open\n- [x] Done\n";
    let repo = testing::repo("markdown-task-click", &[("a.md", text)]);
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    let shown = |cx: &mut VisualTestContext| (preview(&window, cx), rendered_text(&window, cx));
    let before = shown(&mut cx);
    for name in ["task Open", "task Done"] {
        click_at(cx.debug_bounds(name).unwrap().center(), &mut cx);
        assert_eq!(shown(&mut cx), before);
    }
    assert_eq!(std::fs::read_to_string(repo.join("a.md")).unwrap(), text);
}

#[test]
fn a_nested_task_list_keeps_its_indent() {
    let mut app = app_with_real_text();
    let repo = testing::repo("markdown-task-nested", &[("a.md", "- [ ] a\n  - [ ] b\n")]);
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    let (outer, inner) = (
        cx.debug_bounds("task a").unwrap(),
        cx.debug_bounds("task b").unwrap(),
    );
    // The nested list starts where the text of its item starts.
    let gap = px(crate::look::TASK_BOX_GAP);
    assert_eq!(inner.left(), outer.right() + gap);
    assert!(inner.top() > outer.bottom());
}
