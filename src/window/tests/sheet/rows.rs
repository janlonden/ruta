//! The sheet's header and footer (`docs/design.md`, Look and Mouse): an icon, the file's name
//! and its folder from the left with the close button at the right of the header, and the
//! switch of segments, "Copy path" and "Open in editor" in the footer under the body.

use gpui::{Bounds, FontWeight, TestAppContext};

use super::super::system::{SIZES, assert_near, control, set_font_size};
use super::super::toolbar::app_with_real_text;
use super::*;

/// A window of 1600 by 800 logical pixels with the sidebar hidden, showing `path`, the one
/// file of a repo, in the preview.
fn preview_of(
    name: &str,
    path: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx, _) = window_with_file(name, path, b"a\n", size(px(1600.), px(800.)), cx);
    (window, cx)
}

/// An icon's side at `font_size`: 16 at the default font size, grown in whole pixels.
fn icon(font_size: f32) -> f32 {
    (16. * font_size / 12.).round()
}

#[gpui::test]
fn the_header_and_the_footer_are_a_control_and_16_high_and_the_headers_icons_lie_12_inside(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = preview_of("bars-header", "docs/a.txt", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        let sheet = sheet(&mut cx);
        let (header, footer) = (
            bounds("preview-header", &mut cx),
            bounds("preview-footer", &mut cx),
        );
        assert_near(header.top() - sheet.top(), 0., &at("the header's top"));
        assert_near(
            sheet.bottom() - footer.bottom(),
            0.,
            &at("the footer's bottom"),
        );
        let bar = control(font_size) + 16.;
        assert_near(header.size.height, bar, &at("the header's height"));
        assert_near(footer.size.height, bar, &at("the footer's height"));
        let file_icon = bounds("preview-icon", &mut cx);
        assert_near(file_icon.left() - sheet.left(), 12., &at("the file's icon"));
        // The close button has no fill, so its box hangs past the 12 line and its icon, in its
        // middle, ends on it.
        let close = bounds("preview-Close", &mut cx);
        assert_near(
            close.size.width,
            control(font_size),
            &at("the close button's width"),
        );
        let close_icon = close.right() - px((control(font_size) - icon(font_size)) / 2.);
        assert_near(sheet.right() - close_icon, 12., &at("the close icon's end"));
    }
}

#[gpui::test]
fn above_font_size_24_the_close_button_stays_inside_the_preview_and_its_icon_ends_12_from_the_edge(
    cx: &mut TestAppContext,
) {
    // Wide enough for the panel beside the grid at font size 36, which is 1200 wide.
    let (_, mut cx, _) =
        window_with_file("bars-large", "a.txt", b"a\n", size(px(3000.), px(800.)), cx);
    let font_size = 36.;
    set_font_size(font_size, &mut cx);
    for place in ["preview-sheet", "preview-panel"] {
        let at = |what: &str| format!("{what} in {place}");
        let edge = bounds(place, &mut cx);
        let close = bounds("preview-Close", &mut cx);
        assert!(close.right() <= edge.right(), "{}", at("the close button"));
        let close_icon = close.right() - (close.size.width - px(icon(font_size))) / 2.;
        assert_near(edge.right() - close_icon, 12., &at("the close icon's end"));
        click("preview-Move", 1, &mut cx);
    }
}

#[gpui::test]
fn the_switch_starts_8_inside_the_footer_and_the_filled_button_ends_8_from_its_edge(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = preview_of("bars-footer", "a.md", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        let (sheet, footer) = (sheet(&mut cx), bounds("preview-footer", &mut cx));
        let switch = bounds("preview-switch", &mut cx);
        assert_near(switch.left() - sheet.left(), 8., &at("the switch's start"));
        let open = bounds("preview-Open in editor", &mut cx);
        assert_near(
            sheet.right() - open.right(),
            8.,
            &at("the filled button's end"),
        );
        let copy = bounds("preview-Copy path", &mut cx);
        assert_near(
            open.left() - copy.right(),
            8.,
            &at("the space between the buttons"),
        );
        for (what, part) in [
            ("the switch", switch),
            ("Copy path", copy),
            ("Open in editor", open),
        ] {
            assert_near(
                part.top() - footer.top(),
                8.,
                &at(&format!("the space above {what}")),
            );
            assert_near(
                footer.bottom() - part.bottom(),
                8.,
                &at(&format!("the space under {what}")),
            );
        }
    }
}

/// How the footer shows its buttons, from the widest form to the narrowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Footer {
    /// Both buttons show their labels and keys.
    Keys,
    /// Both buttons show their labels without keys.
    Labels,
    /// "Copy path" shows only its icon, and "Open in editor" its label.
    CopyPathIcon,
    /// A button lies past the footer's end or over the switch, so the footer cuts it.
    Cut,
}

/// How the footer in `cx` shows its buttons.
fn footer(cx: &mut VisualTestContext) -> Footer {
    let footer = bounds("preview-footer", cx);
    let switch = bounds("preview-switch", cx);
    let copy = bounds("preview-Copy path", cx);
    let open = bounds("preview-Open in editor", cx);
    let inside =
        copy.left() >= switch.right() + px(7.5) && open.right() <= footer.right() - px(7.5);
    if !inside {
        return Footer::Cut;
    }
    let (with_label, open_label, icon) = cx.update(|window, cx| {
        (
            look::Button::new(look::ButtonWeight::Gray, "Copy path")
                .with_icon(look::Icon::Copy)
                .width(window, cx),
            look::Button::new(look::ButtonWeight::Filled, "Open in editor").width(window, cx),
            look::control_height(cx),
        )
    });
    let is =
        |drawn: Bounds<Pixels>, wanted: f32| (f32::from(drawn.size.width) - wanted).abs() < 0.5;
    let has_key = |drawn: Bounds<Pixels>, label: f32| f32::from(drawn.size.width) > label + 10.;
    if has_key(copy, with_label) && has_key(open, open_label) {
        Footer::Keys
    } else if is(copy, with_label) && is(open, open_label) {
        Footer::Labels
    } else if is(copy, icon) && is(open, open_label) {
        Footer::CopyPathIcon
    } else {
        Footer::Cut
    }
}

#[test]
fn a_narrowing_sheet_drops_the_keys_then_the_label_of_copy_path_before_it_cuts_a_button() {
    let mut app = app_with_real_text();
    let (_, mut cx) = preview_of("bars-narrow", "a.md", &mut app);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let mut shown = Vec::new();
        for width in (300..=1000).rev().step_by(10) {
            cx.simulate_resize(size(px(width as f32), px(800.)));
            let now = footer(&mut cx);
            if shown.last() != Some(&now) {
                shown.push(now);
            }
        }
        assert!(
            shown.is_sorted(),
            "at size {font_size}, the footer went from wide to narrow as {shown:?}"
        );
        for form in [Footer::Keys, Footer::Labels, Footer::CopyPathIcon] {
            assert!(shown.contains(&form), "at size {font_size}: {shown:?}");
        }
    }
}

#[gpui::test]
fn in_a_footer_too_narrow_for_the_buttons_beside_the_switch_a_click_on_the_switch_switches(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = preview_of("bars-too-narrow", "a.md", cx);
    cx.simulate_resize(size(px(300.), px(800.)));
    let source = bounds("preview-Source", &mut cx);
    let copy = bounds("preview-Copy path", &mut cx);
    // The buttons are wider than the room beside the switch, so "Copy path" reaches under
    // "Source".
    let (left, right) = (copy.left().max(source.left()), source.right());
    assert!(left < right, "{copy:?} doesn't reach {source:?}");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
    click_at(point((left + right) / 2., source.center().y), 1, &mut cx);
    assert!(shows_source(&window, &mut cx));
    assert_eq!(clipboard(&mut cx).as_deref(), Some("before"));
}

#[test]
fn close_is_as_far_from_the_sheets_top_as_the_buttons_are_from_its_bottom() {
    let mut app = app_with_real_text();
    let (_, mut cx) = preview_of("rows-bars", "a.txt", &mut app);
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.run_until_parked();
        let sheet = sheet(&mut cx);
        let close = bounds("preview-Close", &mut cx);
        let open = bounds("preview-Open in editor", &mut cx);
        let above = f32::from(close.top() - sheet.top());
        let below = f32::from(sheet.bottom() - open.bottom());
        // GPUI snaps each edge to a device pixel, half a point here, so the two spaces of
        // 8.25 may round to 8 and 8.5.
        assert!(
            (above - below).abs() <= 0.5,
            "at a change of {change}: {above} above Close, {below} under the buttons"
        );
    }
}

#[gpui::test]
fn the_body_lies_12_pixels_from_the_sheets_sides_between_the_header_and_the_footer(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = preview_of("rows-body", "a.txt", cx);
    let (sheet, body) = (sheet(&mut cx), bounds("preview-body", &mut cx));
    assert_eq!(f32::from(body.left() - sheet.left()), 12.);
    assert_eq!(f32::from(sheet.right() - body.right()), 12.);
    assert_eq!(body.top(), bounds("preview-header", &mut cx).bottom());
    assert_eq!(body.bottom(), bounds("preview-footer", &mut cx).top());
}

#[test]
fn the_name_follows_the_icon_and_a_folder_longer_than_the_header_is_cut_short_before_close() {
    let mut app = app_with_real_text();
    let segment = "a-folder-with-a-name-long-enough-to-matter";
    let folder = [segment; 4].join("/");
    let (_, mut cx) = preview_of("rows-long-folder", &format!("{folder}/a.txt"), &mut app);
    let sheet = sheet(&mut cx);
    let shown = bounds("preview-folder", &mut cx);
    let full = cx.update(|window, cx| look::text_width(&folder, FontWeight::NORMAL, window, cx));
    assert!(f32::from(shown.size.width) < full, "{shown:?}");
    let close = bounds("preview-Close", &mut cx);
    assert!(shown.right() <= close.left(), "{shown:?} {close:?}");
    assert!(close.right() <= sheet.right() && close.left() >= sheet.left());
    let name = bounds("preview-name", &mut cx);
    let full = cx.update(|window, cx| look::text_width("a.txt", FontWeight::MEDIUM, window, cx));
    assert!(f32::from(name.size.width) >= full.floor(), "{name:?}");
    let icon = bounds("preview-icon", &mut cx);
    assert_eq!(f32::from(name.left() - icon.right()), 8.);
    assert_eq!(f32::from(shown.left() - name.right()), 8.);
}

/// The labels of the segments of the switch in the footer, or `None` without a switch.
fn segments(cx: &mut VisualTestContext) -> Option<Vec<&'static str>> {
    cx.run_until_parked();
    let switch = cx.debug_bounds("preview-switch")?;
    let labels = ["Rendered", "Source", "Unified", "Side by side"]
        .into_iter()
        .filter(|label| {
            cx.debug_bounds(format!("preview-{label}").leak())
                .is_some_and(|segment| switch.contains(&segment.center()))
        })
        .collect();
    Some(labels)
}

#[gpui::test]
fn a_markdown_file_has_a_switch_of_rendered_and_source_and_a_text_file_none(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo(
        "rows-switch-segments",
        &[("a.md", "# A\n"), ("b.txt", "b\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.md", "b.txt"]
    });
    press("cmd-shift-e enter", &mut cx);
    wait_for("the Markdown loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Markdown { .. }))
    });
    assert_eq!(segments(&mut cx), Some(vec!["Rendered", "Source"]));

    press("escape down enter", &mut cx);
    wait_for("the text loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Text { .. }))
    });
    assert_eq!(segments(&mut cx), None);
    bounds("preview-Copy path", &mut cx);
    bounds("preview-Open in editor", &mut cx);
}

/// A window of 1600 by 800 logical pixels in a repo with a folder and a Markdown file, whose
/// sidebar lists `dir` and `a.md`.
fn window_with_markdown(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(name, &[("a.md", "# A\n"), ("dir/x.txt", "x\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["dir", "a.md"]
    });
    (window, cx, repo)
}

/// Opens the preview of `a.md` with a double click, which gives the preview the keyboard.
fn open_markdown(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    click("sidebar-entry-1", 2, cx);
    wait_for("the Markdown loads", cx, |cx| {
        matches!(preview(window, cx), Some(Preview::Markdown { .. }))
    });
    assert!(preview_has_keyboard(window, cx));
}

/// Clicks the folder above `a.md`, which gives the sidebar the keyboard and leaves the preview
/// open.
fn give_the_sidebar_the_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    click_sidebar_under_the_preview("sidebar-entry-0", cx);
    assert!(preview(window, cx).is_some());
    assert!(sidebar_has_keyboard(window, cx));
}

/// The text on the clipboard.
fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui::test]
fn a_click_on_copy_path_copies_the_previewed_file_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, repo) = window_with_markdown("rows-copy", cx);
    let path = repo.join("a.md").display().to_string();
    open_markdown(&window, &mut cx);
    click("preview-Copy path", 1, &mut cx);
    assert_eq!(clipboard(&mut cx), Some(path.clone()));
    assert!(preview_has_keyboard(&window, &mut cx));

    give_the_sidebar_the_keyboard(&window, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    click("preview-Copy path", 1, &mut cx);
    assert_eq!(clipboard(&mut cx), Some(path));
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

/// Whether the preview shows the source of its Markdown file.
fn shows_source(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).source_text(cx).is_some())
        })
        .unwrap()
}

#[gpui::test]
fn a_click_on_a_segment_shows_its_form_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _) = window_with_markdown("rows-switch", cx);
    open_markdown(&window, &mut cx);
    click("preview-Rendered", 1, &mut cx);
    assert!(!shows_source(&window, &mut cx));
    click("preview-Source", 1, &mut cx);
    assert!(shows_source(&window, &mut cx));
    click("preview-Source", 1, &mut cx);
    assert!(shows_source(&window, &mut cx));

    give_the_sidebar_the_keyboard(&window, &mut cx);
    click("preview-Rendered", 1, &mut cx);
    assert!(!shows_source(&window, &mut cx));
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn two_clicks_on_a_segment_before_the_footer_draws_again_show_its_form(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_markdown("rows-switch-twice", cx);
    open_markdown(&window, &mut cx);
    let source = bounds("preview-Source", &mut cx).center();
    let press = gpui::MouseDownEvent {
        position: source,
        modifiers: Modifiers::default(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    };
    // Both presses reach the listeners of the footer drawn with "Rendered" raised, as a second
    // click does while the first one builds the source on the main thread.
    cx.update(|window, cx| {
        window.dispatch_event(PlatformInput::MouseDown(press.clone()), cx);
        window.dispatch_event(PlatformInput::MouseDown(press), cx);
    });
    assert!(shows_source(&window, &mut cx));
}

/// The number of terminals in the grid.
fn terminals(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> usize {
    window
        .read_with(cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap()
}

#[gpui::test]
fn a_click_on_open_in_editor_opens_the_previewed_file_with_the_keyboard_in_the_preview_or_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, repo) = window_with_markdown("rows-editor", cx);
    let editor = "sh -c 'basename \"$1\" >> opened' editor";
    apply_config_with(|config| config.editor = Some(editor.into()), &mut cx);
    let opened = |times: usize| {
        std::fs::read_to_string(repo.join("opened"))
            .is_ok_and(|text| text == "a.md\n".repeat(times))
    };
    open_markdown(&window, &mut cx);
    click("preview-Open in editor", 1, &mut cx);
    assert_eq!(terminals(&window, &mut cx), 2);
    wait_for("the editor command runs", &mut cx, |_| opened(1));

    open_markdown(&window, &mut cx);
    give_the_sidebar_the_keyboard(&window, &mut cx);
    click("preview-Open in editor", 1, &mut cx);
    assert_eq!(terminals(&window, &mut cx), 3);
    wait_for("the editor command runs again", &mut cx, |_| opened(2));
}

/// Screenshots of the buttons, in the window of 720 by 360 logical pixels with the sidebar.
/// The sheet spans x = 288 to 689 and y = 68 to 329.
mod screenshots {
    use super::*;
    use crate::actions::{OpenEntry, ShowFileTree};
    use crate::colors::Theme;

    /// The footer under the body, inside the sheet.
    const FOOTER: (Range<f32>, Range<f32>) = (172.0..552.0, 290.0..329.0);
    /// The right end of the header, where the close button is.
    const CLOSE: (Range<f32>, Range<f32>) = (432.0..561.0, 68.0..110.0);

    /// Opens the preview of a text file, and checks that "Copy path" has the background of a
    /// selected entry on the sheet, 6 % of the text color over the focused terminal's
    /// background within a step of rounding of the blend, and that the close button has no
    /// fill.
    fn copy_path_has_the_background_of_a_selected_entry(name: &str, theme: &Theme, dark: bool) {
        let repo = testing::repo(name, &[("a.txt", "a\n")]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        follow_appearance(&mut cx, window, appearance(dark));
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        let fill = look::text_mix(theme, 0.06);
        assert_ne!(rgb(fill), theme.terminal_background);
        // "Copy path" is at least 20 by 20 pixels.
        let area = 20. * 20. * SCALE * SCALE;
        let (xs, ys) = FOOTER;
        assert!(count(&image, xs, ys, near(fill.to_rgb())) > area as usize);
        let (xs, ys) = CLOSE;
        assert!(count(&image, xs, ys, near(fill.to_rgb())) < (area / 4.) as usize);
    }

    #[test]
    fn copy_path_has_the_background_of_a_selected_entry_in_light_mode() {
        copy_path_has_the_background_of_a_selected_entry(
            "shot-buttons-light",
            &Theme::light(),
            false,
        );
    }

    #[test]
    fn copy_path_has_the_background_of_a_selected_entry_in_dark_mode() {
        copy_path_has_the_background_of_a_selected_entry("shot-buttons-dark", &Theme::dark(), true);
    }
}
