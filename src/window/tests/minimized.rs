//! Minimizing, titles and marks in a window driven by the default keys.

use gpui::TestAppContext;

use super::*;
use crate::actions::{MinimizeTerminal, RenameTerminal, RestoreMinimized};
use crate::process;
use crate::status::{Ending, Mark};

#[gpui::test]
fn cmd_m_minimizes_and_cmd_1_restores_every_rectangle(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("restore"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t cmd-t"));
    let before = rects(&window, &mut cx);
    let third = focused(&window, &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(rects(&window, &mut cx).len(), 2);
    let bar = minimized(&window, &mut cx);
    assert_eq!(bar.len(), 1);
    assert_eq!(bar[0].id, third);
    assert_eq!(bar[0].title, "sh");
    assert_eq!(bar[0].mark, Mark::Idle);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), first);
    cx.simulate_keystrokes(&crate::test_keys("cmd-1"));
    assert_eq!(rects(&window, &mut cx), before);
    assert_eq!(minimized(&window, &mut cx), Vec::new());
    assert_eq!(focused(&window, &mut cx), third);
    assert!(has_keyboard(&window, third, &mut cx));
}

#[gpui::test]
fn restoring_from_the_palette_closes_the_preview_and_the_restored_terminal_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("restore-preview", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let restored = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    open_from_file_search(&window, &mut cx);

    // The scope Terminals lists the terminal on the grid, then the minimized one.
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p tab down enter"));
    assert_eq!(preview(&window, &mut cx), None);
    assert_eq!(focused(&window, &mut cx), restored);
    assert!(has_keyboard(&window, restored, &mut cx));
}

#[gpui::test]
fn a_minimized_command_that_is_killed_gets_the_ended_mark_until_restored(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("ended"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let server = focused(&window, &mut cx);
    testing::type_line_at_once("sleep 30", &mut cx);
    wait_for("the title names the command", &mut cx, |cx| {
        window
            .read_with(cx, |this, _| {
                this.status(server).unwrap().title() == "sleep"
            })
            .unwrap()
    });
    assert_eq!(
        window
            .read_with(&cx, |this, _| this.status(server).unwrap().mark())
            .unwrap(),
        Mark::Running
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(minimized(&window, &mut cx)[0].mark, Mark::Running);
    assert_eq!(focused(&window, &mut cx), first);

    let group = window
        .read_with(&cx, |this, cx| {
            this.terminal(server)
                .unwrap()
                .read(cx)
                .pty()
                .probe()
                .foreground
                .unwrap()
                .pid as i32
        })
        .unwrap();
    process::terminate_group(group);
    wait_for("the ended mark", &mut cx, |cx| {
        minimized(&window, cx)[0].mark == Mark::Ended(Ending::Finished)
    });
    assert_eq!(minimized(&window, &mut cx)[0].title, "sleep");

    cx.simulate_keystrokes(&crate::test_keys("cmd-1"));
    let status = window
        .read_with(&cx, |this, _| this.status(server).unwrap().clone())
        .unwrap();
    assert_eq!(status.mark(), Mark::Idle);
    assert_eq!(status.title(), "sh");
}

#[gpui::test]
fn the_last_terminal_can_be_minimized_and_restored(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("last"), cx);
    let only = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(rects(&window, &mut cx), Vec::new());
    assert_eq!(minimized(&window, &mut cx).len(), 1);

    cx.simulate_keystrokes(&crate::test_keys("cmd-1"));
    assert_eq!(
        rects(&window, &mut cx),
        vec![(only, rect(0, 0, COLUMNS, ROWS))]
    );
    assert!(has_keyboard(&window, only, &mut cx));
}

#[gpui::test]
fn a_minimized_terminal_whose_shell_exits_leaves_the_shelf(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("exits"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    exit_shell(&window, second, &mut cx);
    wait_for("the terminal closes", &mut cx, |cx| {
        minimized(&window, cx).is_empty()
    });
    assert_eq!(rects(&window, &mut cx).len(), 1);
}

#[gpui::test]
fn rename_sets_the_title_and_an_empty_rename_returns_to_the_automatic_one(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("rename"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("a p i space x backspace enter"));
    assert_eq!(title(&window, id, &mut cx), "api");
    assert!(has_keyboard(&window, id, &mut cx));

    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("z escape"));
    assert_eq!(title(&window, id, &mut cx), "api");

    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("backspace backspace backspace enter"));
    assert_eq!(title(&window, id, &mut cx), "sh");
}

#[gpui::test]
fn osc_0_sets_the_title_and_a_popped_reset_brings_back_the_shells_name(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("program-title-reset"), cx);
    let id = focused(&window, &mut cx);
    // CSI 22 t pushes the title the program had, none, and CSI 23 t pops it again, which
    // alacritty reports as a reset of the title.
    testing::type_line_at_once(r"printf '\033[22t\033]0;hello\007'", &mut cx);
    wait_for("OSC 0 sets the title", &mut cx, |cx| {
        title(&window, id, cx) == "hello"
    });
    testing::type_line_at_once(r"printf '\033[23t'", &mut cx);
    wait_for("the reset brings back the shell's name", &mut cx, |cx| {
        title(&window, id, cx) == "sh" && cx.window_title().as_deref() == Some("sh")
    });
}

#[gpui::test]
fn a_window_without_a_focused_terminal_is_titled_with_the_apps_name(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("no-focused-title"), cx);
    wait_for("the window has the terminal's title", &mut cx, |cx| {
        cx.window_title().as_deref() == Some("sh")
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    wait_for("the window has the app's name", &mut cx, |cx| {
        cx.window_title().as_deref() == Some(crate::APP_NAME)
    });
}

#[gpui::test]
fn a_title_the_program_sets_titles_the_terminal_and_the_window_follows_the_focus(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("program-title"), cx);
    let first = focused(&window, &mut cx);
    let title = |cx: &mut VisualTestContext| title(&window, first, cx);
    testing::type_line_at_once(r"printf '\033]2;hello\007'", &mut cx);
    wait_for("the program's title shows", &mut cx, |cx| {
        title(cx) == "hello" && cx.window_title().as_deref() == Some("hello")
    });

    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    wait_for("the window has the new terminal's title", &mut cx, |cx| {
        cx.window_title().as_deref() == Some("sh")
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    wait_for(
        "the window has the first terminal's title again",
        &mut cx,
        |cx| cx.window_title().as_deref() == Some("hello"),
    );

    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("a p i enter"));
    assert_eq!(title(&mut cx), "api");
    wait_for("the window has the rename", &mut cx, |cx| {
        cx.window_title().as_deref() == Some("api")
    });

    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes(&crate::test_keys("backspace backspace backspace enter"));
    testing::type_line_at_once(r"printf '\033]2;\007'", &mut cx);
    wait_for(
        "an empty title from the program brings back the shell's name",
        &mut cx,
        |cx| title(cx) == "sh" && cx.window_title().as_deref() == Some("sh"),
    );
}

/// The screenshot window has the light theme.
mod screenshots {
    use super::*;
    use crate::colors::Theme;

    fn red() -> Rgb {
        Theme::light().ansi[1]
    }

    fn green() -> Rgb {
        Theme::light().green()
    }

    // The Shelf is a control high, 28 pixels, and 8 above the window's bottom edge. Its first
    // entry starts 8 from the window's left edge, and is wider on Linux, where its key is
    // longer.
    const SHELF_X: Range<f32> = 8.0..240.0;
    const SHELF_Y: Range<f32> = 206.0..230.0;
    // The grid ends 8 above the Shelf, at 196, and the space between them is the window's.
    const OVER_SHELF_Y: Range<f32> = 198.0..202.0;
    // The first terminal's mark in its title row is near (22, 58.5).
    const TITLE_ROW_MARK_X: Range<f32> = 16.0..28.0;
    const TITLE_ROW_MARK_Y: Range<f32> = 52.0..65.0;

    #[test]
    fn the_shelf_shows_while_a_terminal_is_minimized() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-bar"));
        dispatch(&mut cx, window, NewTerminal);
        let before = screenshot(&mut cx, window);
        // An entry's title has the text color, and the bottom of a terminal may have it too,
        // so the test counts the pixels of that color.
        let terminals = count(&before, SHELF_X, SHELF_Y, is(Theme::light().foreground));

        dispatch(&mut cx, window, MinimizeTerminal);
        let after = screenshot(&mut cx, window);
        dump(&after, "shelf");
        assert!(count(&after, SHELF_X, SHELF_Y, is(Theme::light().foreground)) > terminals);
        // An idle terminal's mark is a hollow dot.
        assert!(!area_has(
            &after,
            SHELF_X,
            SHELF_Y,
            is(Theme::light().accent)
        ));
        assert!(!area_has(&after, SHELF_X, SHELF_Y, is(red())));
        // The grid ends over the Shelf: the terminal that is left reaches 8 above it.
        assert!(area_has(
            &after,
            300.0..400.0,
            188.0..195.0,
            is(Theme::light().terminal_background)
        ));
        assert!(!area_has(
            &after,
            300.0..400.0,
            OVER_SHELF_Y,
            is(Theme::light().terminal_background)
        ));

        dispatch(&mut cx, window, RestoreMinimized(0));
        let restored = screenshot(&mut cx, window);
        assert_eq!(
            count(&restored, SHELF_X, SHELF_Y, is(Theme::light().foreground)),
            terminals
        );
    }

    #[test]
    fn the_marks_show_running_and_then_ended_in_the_shelf() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-marks"));
        let id = window
            .read_with(&cx, |this, _| this.arrangement().focused())
            .unwrap()
            .unwrap();
        let idle = screenshot(&mut cx, window);
        assert!(!area_has(
            &idle,
            TITLE_ROW_MARK_X,
            TITLE_ROW_MARK_Y,
            is(Theme::light().accent)
        ));

        window
            .read_with(&cx, |this, cx| {
                this.terminal(id)
                    .unwrap()
                    .read(cx)
                    .pty()
                    .write(b"sleep 30\r".to_vec());
            })
            .unwrap();
        // The title waits until the shell's copy in the new group has become `sleep`, which
        // a signal must reach.
        wait_until("sleep runs", &mut cx, window, |this, _| {
            let status = this.status(id).unwrap();
            status.mark() == Mark::Running && status.title() == "sleep"
        });
        let running = screenshot(&mut cx, window);
        dump(&running, "running");
        assert!(area_has(
            &running,
            TITLE_ROW_MARK_X,
            TITLE_ROW_MARK_Y,
            is(Theme::light().accent)
        ));

        dispatch(&mut cx, window, MinimizeTerminal);
        let minimized = screenshot(&mut cx, window);
        dump(&minimized, "minimized");
        assert!(area_has(
            &minimized,
            SHELF_X,
            SHELF_Y,
            is(Theme::light().accent)
        ));
        assert!(!area_has(&minimized, SHELF_X, SHELF_Y, is(red())));

        let group = window
            .read_with(&cx, |this, cx| {
                this.terminal(id)
                    .unwrap()
                    .read(cx)
                    .pty()
                    .probe()
                    .foreground
                    .unwrap()
                    .pid as i32
            })
            .unwrap();
        process::terminate_group(group);
        // `/bin/sh` reports no exit status, so the command counts as finished.
        wait_until("the ended mark", &mut cx, window, |this, _| {
            this.status(id).unwrap().mark() == Mark::Ended(Ending::Finished)
        });
        let ended = screenshot(&mut cx, window);
        dump(&ended, "ended");
        assert!(area_has(&ended, SHELF_X, SHELF_Y, is(green())));
        assert!(!area_has(&ended, SHELF_X, SHELF_Y, is(red())));
        assert!(!area_has(
            &ended,
            SHELF_X,
            SHELF_Y,
            is(Theme::light().accent)
        ));
    }

    #[test]
    fn the_ended_mark_of_a_failed_command_is_red_in_the_shelf() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-failed"));
        let id = window
            .read_with(&cx, |this, _| this.arrangement().focused())
            .unwrap()
            .unwrap();
        dispatch(&mut cx, window, MinimizeTerminal);
        // `/bin/sh` gets no shell integration, so the command prints the marks a shell with
        // integration prints around a command that fails.
        window
            .read_with(&cx, |this, cx| {
                this.terminal(id)
                    .unwrap()
                    .read(cx)
                    .pty()
                    .write(b"printf '\\033]133;C\\007\\033]133;D;1\\007'\r".to_vec());
            })
            .unwrap();
        wait_until("the ended mark", &mut cx, window, |this, _| {
            this.status(id).unwrap().mark() == Mark::Ended(Ending::Failed)
        });
        let failed = screenshot(&mut cx, window);
        dump(&failed, "failed");
        assert!(area_has(&failed, SHELF_X, SHELF_Y, is(red())));
        assert!(!area_has(&failed, SHELF_X, SHELF_Y, is(green())));
    }
}
