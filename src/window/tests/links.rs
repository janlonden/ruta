//! Links in a terminal's text: a URL or an OSC 8 hyperlink that the link modifier, `⌘` on macOS
//! and Ctrl on Linux, shows and opens (`docs/design.md`, Mouse). GPUI's test platform records
//! the URL that `open_url` gets, and `opened_url` reads it.

use alacritty_terminal::grid::Dimensions;
use gpui::{Modifiers, Pixels, Point, TestAppContext};

use super::mouse::text_point;
use super::*;

/// `⌘` on macOS and Ctrl on Linux.
fn link_modifier() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    }
}

/// Runs `command` after `clear` in the terminal with the keyboard, and waits until the screen
/// starts with `shown`.
fn run(
    command: &str,
    shown: &str,
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    type_line(&format!("clear; {command}"), cx);
    wait_for("the shell prints the line", cx, |cx| {
        screen_text(window, id, cx).starts_with(shown)
    });
}

#[gpui::test]
fn a_click_with_the_link_modifier_opens_a_url_in_the_text(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-url"), cx);
    let id = focused(&window, &mut cx);
    run(
        "echo https://example.com/$((6*7)).",
        "https://example.com/42.",
        &window,
        id,
        &mut cx,
    );

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/42"));
}

#[gpui::test]
fn a_click_with_the_link_modifier_opens_an_osc_8_hyperlink(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-osc-8"), cx);
    let id = focused(&window, &mut cx);
    run(
        r"printf '\033]8;;mailto:jan@example.com\033\\mail\033]8;;\033\\ me\n'",
        "mail me",
        &window,
        id,
        &mut cx,
    );

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("mailto:jan@example.com"));
}

#[gpui::test]
fn a_url_that_wraps_onto_the_next_line_opens_whole(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-wrap"), cx);
    let id = focused(&window, &mut cx);
    let columns = read_term(&window, id, &mut cx, Dimensions::columns);
    // The URL fills the first line and goes on into the second.
    let path = "7".repeat(columns);
    run(
        &format!("echo https://example.com/{path}"),
        "https://example.com/7",
        &window,
        id,
        &mut cx,
    );

    // The first character of the second line.
    cx.simulate_click(text_point(1., 1.), link_modifier());
    cx.run_until_parked();
    let url = format!("https://example.com/{path}");
    assert_eq!(cx.opened_url(), Some(url));
}

#[gpui::test]
fn a_click_with_the_link_modifier_in_mouse_mode_opens_the_link_and_reports_nothing(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-mouse-mode"), cx);
    let id = focused(&window, &mut cx);
    run(
        "echo https://example.com/mouse",
        "https://example.com/mouse",
        &window,
        id,
        &mut cx,
    );
    // The program clears nothing, so the URL stays on the first line.
    type_line(
        "sh -c 'stty -echo -icanon; printf \"\\033[?1000h\\033[?1006h\"; exec cat -v'",
        &mut cx,
    );
    wait_for("the program turns on mouse mode", &mut cx, |cx| {
        read_term(&window, id, cx, |term| {
            term.mode()
                .contains(alacritty_terminal::term::TermMode::SGR_MOUSE)
        })
    });

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/mouse")
    );
    // A plain click reaches the program, after the link's click, which didn't.
    cx.simulate_click(text_point(1., 0.), Modifiers::default());
    wait_for("the program prints the plain click", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("^[[<0;1;1M^[[<0;1;1m")
    });
    let text = screen_text(&window, id, &mut cx);
    assert_eq!(text.matches("^[[<").count(), 2, "{text}");
}

#[gpui::test]
fn a_plain_click_on_a_url_selects_and_opens_nothing(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-plain"), cx);
    let id = focused(&window, &mut cx);
    run(
        "echo https://example.com/plain",
        "https://example.com/plain",
        &window,
        id,
        &mut cx,
    );

    let double_click = |cx: &mut VisualTestContext| {
        for click_count in 1..=2 {
            cx.simulate_event(gpui::MouseDownEvent {
                position: text_point(1., 0.),
                modifiers: Modifiers::default(),
                button: gpui::MouseButton::Left,
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: text_point(1., 0.),
                modifiers: Modifiers::default(),
                button: gpui::MouseButton::Left,
                click_count,
            });
        }
        cx.run_until_parked();
    };
    double_click(&mut cx);
    assert_eq!(cx.opened_url(), None);
    let selected = super::mouse::selection(&window, id, &mut cx).unwrap_or_default();
    assert!(selected.starts_with("https"), "selected {selected:?}");
}

#[gpui::test]
fn a_click_with_the_link_modifier_on_an_unfocused_terminal_only_focuses_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = super::mouse::two_terminals("link-first-click", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    run(
        "echo https://example.com/first",
        "https://example.com/first",
        &window,
        left,
        &mut cx,
    );
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert!(!has_keyboard(&window, left, &mut cx));

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert!(has_keyboard(&window, left, &mut cx));
    assert_eq!(cx.opened_url(), None);

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/first")
    );
}

/// The path of the file in the preview, or `None` while the preview is closed.
fn preview_path(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .map(|view| view.read(cx).path().to_path_buf())
        })
        .unwrap()
}

/// Moves the pointer to `position` with the link modifier held, as the user does before a
/// click, so the terminal checks whether the path under it names a file.
fn point_with_link_modifier(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, None, link_modifier());
    cx.run_until_parked();
}

#[gpui::test]
fn a_click_with_the_link_modifier_opens_a_relative_path_in_the_preview(cx: &mut TestAppContext) {
    let repo = testing::repo("link-file", &[("docs/guide.md", "# Guide\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    let id = focused(&window, &mut cx);
    // The path is relative to the shell's folder, which is not the root of the file tree.
    run(
        "cd docs && echo guide.md:$((1+2)):7",
        "guide.md:3:7",
        &window,
        id,
        &mut cx,
    );

    point_with_link_modifier(text_point(1., 0.), &mut cx);
    cx.simulate_click(text_point(1., 0.), link_modifier());
    wait_for("the preview opens", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    assert_eq!(
        preview_path(&window, &mut cx),
        Some(repo.join("docs/guide.md"))
    );
    assert!(
        matches!(preview(&window, &mut cx), Some(Preview::Markdown { .. })),
        "{:?}",
        preview(&window, &mut cx)
    );
    assert_eq!(cx.opened_url(), None);

    press("escape", &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
}

/// A screenshot window shows the link under the pointer while the link modifier is held.
mod screenshots {
    use gpui::{Capslock, ModifiersChangedEvent, MouseMoveEvent, PlatformInput};

    use super::*;
    use crate::colors::Theme;

    fn send(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, event: PlatformInput) {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(event, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn move_to(line: f32, modifiers: Modifiers) -> PlatformInput {
        PlatformInput::MouseMove(MouseMoveEvent {
            position: text_point(20., line),
            pressed_button: None,
            modifiers,
        })
    }

    fn modifiers_change(modifiers: Modifiers) -> PlatformInput {
        PlatformInput::ModifiersChanged(ModifiersChangedEvent {
            modifiers,
            capslock: Capslock { on: false },
        })
    }

    #[test]
    fn the_link_modifier_underlines_the_link_under_the_pointer_until_it_is_released() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-link-hover"));
        let red = Theme::light().ansi[1];
        // A red URL on the first line of the text, and nothing on the second.
        print(
            &mut cx,
            window,
            "\x1b[?25l\x1b[2J\x1b[H\x1b[31mhttps://example.com/hover\x1b[0m",
        );
        // The lower third of the first line, where the underline goes and the descenders of
        // `p` reach.
        let lower = |cx: &mut HeadlessAppContext| {
            let image = screenshot(cx, window);
            let middle = f32::from(text_point(0., 0.).y);
            count(&image, 0.0..480.0, middle + 3.0..middle + 9.0, is(red))
        };
        let plain = lower(&mut cx);
        // The underline spans the 25 characters of the URL, each more than 7 pixels wide.
        let underlined = |pixels: usize| pixels >= plain + (25.0 * 7.0 * SCALE) as usize;

        send(&mut cx, window, move_to(0., Modifiers::default()));
        assert_eq!(
            lower(&mut cx),
            plain,
            "an underline shows without the modifier"
        );

        send(&mut cx, window, modifiers_change(link_modifier()));
        assert!(
            underlined(lower(&mut cx)),
            "the modifier going down shows no underline"
        );

        send(&mut cx, window, modifiers_change(Modifiers::default()));
        assert_eq!(
            lower(&mut cx),
            plain,
            "the underline stays after the release"
        );

        send(&mut cx, window, move_to(0., link_modifier()));
        assert!(
            underlined(lower(&mut cx)),
            "a move with the modifier shows no underline"
        );

        send(&mut cx, window, move_to(1., link_modifier()));
        assert_eq!(lower(&mut cx), plain, "the underline stays off the link");
    }
}
