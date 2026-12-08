//! The exit status that a shell reports in an OSC 133 mark, from `docs/design.md`, section
//! "Terminal features". `/bin/sh` gets no shell integration, so the test prints the marks.

use gpui::TestAppContext;

use super::*;
use crate::shell_integration::ExitStatus;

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
