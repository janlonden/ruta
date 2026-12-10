//! "Reopen closed terminal": a terminal that the close command ended comes back with its
//! rectangle, rename, folder and old output, and a new shell under it.

use alacritty_terminal::index::{Column, Line};
use gpui::TestAppContext;

use super::*;
use crate::actions::{RenameTerminal, ReopenClosedTerminal};
use crate::claude_notifications::testing::run_claude;
use crate::claude_session::SessionId;

/// The start of the dim line between the old output and the new shell.
const REOPENED: &str = "Reopened, closed at ";

/// Every line of the scrollback and the screen of terminal `id`, with line breaks between them.
fn all_lines(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> String {
    read_term(window, id, cx, |term| {
        let grid = term.grid();
        (grid.topmost_line().0..=grid.bottommost_line().0)
            .map(|line| {
                let row = &grid[Line(line)];
                let text: String = (0..grid.columns())
                    .map(|column| row[Column(column)].c)
                    .collect();
                text.trim_end().to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Renames the focused terminal `name`.
fn rename(name: &str, cx: &mut VisualTestContext) {
    cx.dispatch_action(RenameTerminal);
    testing::type_line_at_once(name, cx);
}

#[gpui::test]
fn a_reopened_terminal_has_its_rectangle_rename_folder_and_old_output_over_a_new_shell(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("reopen");
    let inner = folder.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    rename("api", &mut cx);
    testing::type_line_at_once("cd inner", &mut cx);
    wait_for("the shell changes folder", &mut cx, |cx| {
        folder_of(&window, second, cx).as_ref() == Some(&inner)
    });
    // The marker scrolls into the scrollback, which the reopened terminal shows too.
    testing::type_line_at_once(
        "echo marker-$((6*7)); seq 1 100; echo end-$((6*7))",
        &mut cx,
    );
    wait_for("the shell prints the last line", &mut cx, |cx| {
        screen_text(&window, second, cx).contains("end-42")
    });
    assert!(!screen_text(&window, second, &mut cx).contains("marker-42"));
    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    assert_eq!(rects(&window, &mut cx), vec![(first, rect(0, 0, 24, 12))]);

    cx.dispatch_action(ReopenClosedTerminal);
    let reopened = focused(&window, &mut cx);
    assert_ne!(reopened, second);
    assert_eq!(
        rects(&window, &mut cx),
        vec![(first, rect(0, 0, 12, 12)), (reopened, rect(12, 0, 12, 12))]
    );
    assert!(has_keyboard(&window, reopened, &mut cx));
    assert_eq!(title(&window, reopened, &mut cx), "api");
    wait_for("the new shell starts in the folder", &mut cx, |cx| {
        folder_of(&window, reopened, cx).as_ref() == Some(&inner)
    });
    testing::type_line_at_once("echo after-$((6*7))", &mut cx);
    wait_for("the new shell runs a command", &mut cx, |cx| {
        screen_text(&window, reopened, cx).contains("after-42")
    });
    let shown = all_lines(&window, reopened, &mut cx);
    let (marker, line, after) = (
        shown.find("\nmarker-42\n").unwrap(),
        shown.find(REOPENED).unwrap(),
        shown.find("\nafter-42\n").unwrap(),
    );
    assert!(marker < line && line < after, "{shown}");
    assert!(!shown.contains("--resume"), "{shown}");

    // The window had one closed terminal, and it is back.
    cx.dispatch_action(ReopenClosedTerminal);
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_shell_that_exits_leaves_nothing_to_reopen(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("reopen-exit"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    testing::type_line_at_once("exit", &mut cx);
    wait_for("the terminal closes", &mut cx, |cx| {
        rects(&window, cx) == vec![(first, rect(0, 0, 24, 12))]
    });

    cx.dispatch_action(ReopenClosedTerminal);
    assert_eq!(rects(&window, &mut cx), vec![(first, rect(0, 0, 24, 12))]);
}

#[gpui::test]
fn a_reopened_terminal_that_ran_claude_code_types_claude_resume_into_its_new_shell(
    cx: &mut TestAppContext,
) {
    const SESSION: &str = "83dbcdc2-77e6-4905-acf2-3eb2563223cd";
    let scratch = testing::folder("reopen-claude");
    let sessions = scratch.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let (window, mut cx) = open_without_sidebar(&scratch, cx);
    cx.update(|_, cx| crate::window::set_claude_sessions_folder(sessions.clone(), cx));
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    // A stand-in program named `claude`, in `bin` beside the settings file it names.
    run_claude(window, &scratch.join("settings.json"), &mut cx);
    let pid = window
        .read_with(&cx, |this, cx| {
            let view = this.terminal(second).unwrap().read(cx);
            view.pty().probe().foreground.unwrap().pid as i32
        })
        .unwrap();
    let file = serde_json::json!({ "pid": pid, "sessionId": SESSION, "kind": "interactive" });
    std::fs::write(sessions.join(format!("{pid}.json")), file.to_string()).unwrap();
    let session = SessionId::new(SESSION);
    wait_for("the poll reads the session", &mut cx, |cx| {
        cx.executor().advance_clock(STATUS_INTERVAL);
        cx.run_until_parked();
        window
            .read_with(cx, |this, _| {
                this.status_poll.claude_session(second).cloned()
            })
            .unwrap()
            == session
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    cx.simulate_prompt_answer("Close");
    cx.run_until_parked();
    assert_eq!(rects(&window, &mut cx).len(), 1);

    cx.dispatch_action(ReopenClosedTerminal);
    let reopened = focused(&window, &mut cx);
    let resume = format!("claude --resume {SESSION}");
    wait_for("the new shell gets the line", &mut cx, |cx| {
        let shown = all_lines(&window, reopened, cx);
        shown
            .find(REOPENED)
            .is_some_and(|line| shown[line..].contains(&resume))
    });
}
