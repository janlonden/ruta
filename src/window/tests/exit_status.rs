//! The exit status that a shell reports in an OSC 133 mark and the ended mark it colors, from
//! `docs/design.md`, sections "Terminal features", "Titles and marks" and "Notifications".
//! `/bin/sh` gets no shell integration, so the tests print the marks.

use gpui::TestAppContext;

use super::attention::{activate, mark, notifications};
use super::*;
use crate::shell_integration::ExitStatus;
use crate::status::{Ending, Mark};

fn exit_status(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> ExitStatus {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id)
                .unwrap()
                .read(cx)
                .pty()
                .command_report()
                .exit_status()
        })
        .unwrap()
}

#[gpui::test]
fn a_d_mark_with_code_1_makes_the_exit_status_failed_and_code_0_makes_it_clean(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("exit-status-marks");
    let (window, mut cx) = open(&folder, cx);
    let id = focused(&window, &mut cx);
    assert_eq!(exit_status(&window, id, &mut cx), ExitStatus::Unknown);
    type_line(r"printf '\033]133;D;1\007'", &mut cx);
    wait_for("the terminal's exit status is failed", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Failed(1)
    });
    type_line(r"printf '\033]133;D;0\033\\'", &mut cx);
    wait_for("the terminal's exit status is clean", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Clean
    });
}

/// Opens a window whose ended mark on the grid takes a command of `notify_after_seconds`,
/// with two terminals side by side and the first one focused. Returns the second one.
fn open_two(
    name: &str,
    notify_after_seconds: u64,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let (window, mut cx) = open(&testing::folder(name), cx);
    change_config(
        &format!("notify-after-seconds = {notify_after_seconds}\n"),
        &mut cx,
    );
    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let second = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_ne!(focused(&window, &mut cx), second);
    (window, cx, second)
}

/// A command that runs `sleep 1.5` and fails with exit code 1, between the marks that a shell
/// with integration prints around it.
const LONG_FAILURE: &[u8] = b"printf '\\033]133;C\\007'; sleep 1.5; printf '\\033]133;D;1\\007'\r";

/// A command that fails at once with exit code 1, as its shell's marks tell.
const SHORT_FAILURE: &[u8] = b"printf '\\033]133;C\\007\\033]133;D;1\\007'\r";

/// Waits until the shell of terminal `id` reported the failure, and lets one status poll
/// take it.
fn wait_for_failure(window: &WindowHandle<RutaWindow>, id: TerminalId, cx: &mut VisualTestContext) {
    wait_for("the shell reports the failure", cx, |cx| {
        exit_status(window, id, cx) == ExitStatus::Failed(1)
    });
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
}

#[gpui::test]
fn a_long_command_that_fails_in_a_terminal_without_the_focus_gets_the_red_mark_and_a_notification(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, second) = open_two("ended-long", 1, cx);
    write_to_shell(&window, second, LONG_FAILURE, &mut cx);
    wait_for("the red ended mark", &mut cx, |cx| {
        mark(&window, second, cx) == Mark::Ended(Ending::Failed)
    });
    assert_eq!(title(&window, second, &mut cx), "sleep");
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].title, "sleep");
    assert_eq!(posted[0].body, "Failed with exit code 1");

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);
    assert_eq!(title(&window, second, &mut cx), "sh");
    assert_eq!(notifications(&cx), []);
}

#[gpui::test]
fn a_short_command_gets_no_mark_on_the_grid_and_one_when_minimized(cx: &mut TestAppContext) {
    let (window, mut cx, second) = open_two("ended-short", 1, cx);
    write_to_shell(&window, second, SHORT_FAILURE, &mut cx);
    wait_for_failure(&window, second, &mut cx);
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right cmd-m"));
    assert_eq!(minimized(&window, &mut cx)[0].id, second);
    write_to_shell(&window, second, SHORT_FAILURE, &mut cx);
    wait_for("the red ended mark", &mut cx, |cx| {
        minimized(&window, cx)[0].mark == Mark::Ended(Ending::Failed)
    });
    // A short command posts no notification, also from a minimized terminal.
    assert_eq!(cx.shown_system_notifications(), []);
}

#[gpui::test]
fn with_notify_after_seconds_0_a_long_command_gets_no_mark_on_the_grid(cx: &mut TestAppContext) {
    let (window, mut cx, second) = open_two("ended-zero", 0, cx);
    write_to_shell(&window, second, LONG_FAILURE, &mut cx);
    wait_for_failure(&window, second, &mut cx);
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);
    assert_eq!(cx.shown_system_notifications(), []);
}
