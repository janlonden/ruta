//! The bell, the attention mark and the notification, from `docs/design.md`, sections "Titles
//! and marks" and "Notifications". A shell rings the bell once the test writes to a FIFO, so
//! the test can move the focus or the window's activation first.

use gpui::{SystemNotification, SystemNotificationResponse, TestAppContext};

use super::*;
use crate::command::Platform;
use crate::status::Mark;

/// Makes the FIFO `bell` in `folder` and types a command that reads a line from it, then
/// rings the bell `bells` times and prints `rang-42`. The shell's own `read` waits, so no
/// command runs in the foreground and the title stays the shell's name.
fn ring_on_signal(folder: &Path, bells: usize, cx: &mut VisualTestContext) {
    print_on_signal(folder, &format!("printf '{}'", "\\a".repeat(bells)), cx);
}

/// Makes the FIFO `bell` in `folder` and types a command that reads a line from it, then runs
/// `commands` and prints `rang-42`, as `ring_on_signal` does.
fn print_on_signal(folder: &Path, commands: &str, cx: &mut VisualTestContext) {
    let made = std::process::Command::new("mkfifo")
        .arg(folder.join("bell"))
        .status()
        .unwrap();
    assert!(made.success());
    testing::type_line_at_once(
        &format!("read line < bell; {commands}; echo rang-$((6*7))"),
        cx,
    );
}

/// The command that prints Gemini CLI's OSC 777 notification, ended by BEL.
const OSC_777: &str = "printf '\\033]777;notify;Gemini CLI;Waiting for you\\007'";

/// Writes the line that `ring_on_signal` waits for, and waits until the bells have reached
/// the window.
fn ring(
    folder: &Path,
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    // Opening the FIFO waits until the shell opens it too.
    std::fs::write(folder.join("bell"), "go\n").unwrap();
    wait_for("the shell rings the bell", cx, |cx| {
        screen_text(window, id, cx).contains("rang-42")
    });
    // The reader thread sends the bell before the wakeup that shows the text.
    cx.run_until_parked();
}

pub(super) fn mark(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Mark {
    window
        .read_with(cx, |this, _| this.status(id).unwrap().mark())
        .unwrap()
}

pub(super) fn activate(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

pub(super) fn notifications(cx: &VisualTestContext) -> Vec<SystemNotification> {
    cx.delivered_system_notifications()
}

fn click(notification: &SystemNotification, cx: &mut VisualTestContext) {
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag: notification.tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_bell_in_a_terminal_without_the_focus_gives_the_attention_mark_until_it_is_focused(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("bell-unfocused");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let second = focused(&window, &mut cx);
    ring_on_signal(&folder, 1, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), first);

    ring(&folder, &window, second, &mut cx);
    assert_eq!(mark(&window, second, &mut cx), Mark::Attention);
    // The window is active, so the mark is enough.
    assert_eq!(notifications(&cx), []);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);
}

#[gpui::test]
fn a_bell_in_the_focused_terminal_of_the_active_window_does_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("bell-focused");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let id = focused(&window, &mut cx);
    ring_on_signal(&folder, 1, &mut cx);

    ring(&folder, &window, id, &mut cx);
    assert_eq!(mark(&window, id, &mut cx), Mark::Idle);
    assert_eq!(notifications(&cx), []);
}

#[gpui::test]
fn a_bell_in_an_inactive_window_posts_one_notification_until_the_window_is_activated(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("bell-inactive");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let id = focused(&window, &mut cx);
    ring_on_signal(&folder, 2, &mut cx);
    cx.deactivate_window();

    ring(&folder, &window, id, &mut cx);
    assert_eq!(mark(&window, id, &mut cx), Mark::Attention);
    // A second post with the same tag would replace the first, so only the posts tell.
    let posted = cx.shown_system_notifications();
    assert_eq!(posted.len(), 1, "two bells post one notification");
    assert_eq!(posted[0].title, "sh");
    assert_eq!(
        posted[0].body,
        crate::sidebar::folder_label(&folder, &home_folder(), Platform::current())
    );
    assert_eq!(notifications(&cx), posted);

    activate(&window, &mut cx);
    assert_eq!(mark(&window, id, &mut cx), Mark::Idle);
    assert_eq!(notifications(&cx), []);
    assert_eq!(cx.dismissed_system_notifications(), [posted[0].tag.clone()]);
}

#[gpui::test]
fn osc_777_in_a_terminal_without_the_focus_gives_the_mark_and_posts_its_title_and_body(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("osc-777-unfocused");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let second = focused(&window, &mut cx);
    print_on_signal(&folder, OSC_777, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), first);
    cx.deactivate_window();

    ring(&folder, &window, second, &mut cx);
    assert_eq!(mark(&window, second, &mut cx), Mark::Attention);
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].title, "Gemini CLI");
    assert_eq!(posted[0].body, "Waiting for you");
}

#[gpui::test]
fn osc_777_in_the_focused_terminal_of_the_active_window_does_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("osc-777-focused");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let id = focused(&window, &mut cx);
    print_on_signal(&folder, OSC_777, &mut cx);

    ring(&folder, &window, id, &mut cx);
    assert_eq!(mark(&window, id, &mut cx), Mark::Idle);
    assert_eq!(notifications(&cx), []);
}

#[gpui::test]
fn a_second_notification_sequence_before_the_mark_clears_posts_nothing(cx: &mut TestAppContext) {
    let folder = testing::folder("osc-second");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let id = focused(&window, &mut cx);
    // The pause puts the sequences in two reads.
    print_on_signal(
        &folder,
        &format!("printf '\\033]9;first\\033\\\\'; sleep 0.3; {OSC_777}"),
        &mut cx,
    );
    cx.deactivate_window();

    ring(&folder, &window, id, &mut cx);
    assert_eq!(mark(&window, id, &mut cx), Mark::Attention);
    let posted = cx.shown_system_notifications();
    assert_eq!(posted.len(), 1, "two sequences post one notification");
    // OSC 9 has no title, so the terminal's title stands in.
    assert_eq!(posted[0].title, "sh");
    assert_eq!(posted[0].body, "first");
}

#[gpui::test]
fn a_click_on_the_notification_restores_and_focuses_a_minimized_terminal(cx: &mut TestAppContext) {
    let folder = testing::folder("bell-minimized");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let id = focused(&window, &mut cx);
    let before = rects(&window, &mut cx);
    ring_on_signal(&folder, 1, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    cx.deactivate_window();

    ring(&folder, &window, id, &mut cx);
    assert_eq!(minimized(&window, &mut cx)[0].mark, Mark::Attention);
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);

    click(&posted[0], &mut cx);
    assert_eq!(rects(&window, &mut cx), before);
    assert_eq!(focused(&window, &mut cx), id);
    assert!(has_keyboard(&window, id, &mut cx));
    assert_eq!(mark(&window, id, &mut cx), Mark::Idle);
    assert_eq!(notifications(&cx), []);
}

#[gpui::test]
fn a_click_on_the_notification_closes_an_open_palette_first(cx: &mut TestAppContext) {
    let folder = testing::folder("bell-palette");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let id = focused(&window, &mut cx);
    ring_on_signal(&folder, 1, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left cmd-shift-p"));
    cx.deactivate_window();

    ring(&folder, &window, id, &mut cx);
    click(&notifications(&cx)[0], &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert_eq!(focused(&window, &mut cx), id);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_click_on_the_notification_of_a_terminal_on_the_grid_closes_the_preview(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("bell-preview", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let id = focused(&window, &mut cx);
    ring_on_signal(&repo, 1, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    open_from_file_search(&window, &mut cx);
    cx.deactivate_window();

    ring(&repo, &window, id, &mut cx);
    click(&notifications(&cx)[0], &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert_eq!(focused(&window, &mut cx), id);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn closing_a_terminal_with_the_attention_mark_removes_its_notification(cx: &mut TestAppContext) {
    let folder = testing::folder("bell-close");
    let (window, mut cx) = open(&folder, cx);
    activate(&window, &mut cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    ring_on_signal(&folder, 1, &mut cx);
    cx.deactivate_window();
    ring(&folder, &window, second, &mut cx);
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);

    testing::type_line_at_once("exit", &mut cx);
    wait_for("the terminal closes", &mut cx, |cx| {
        rects(&window, cx).len() == 1
    });
    assert_eq!(notifications(&cx), []);

    // A click on a notification of a terminal that is gone leaves its window where it is.
    click(&posted[0], &mut cx);
    assert_eq!(focused(&window, &mut cx), first);
    let active = window
        .update(&mut cx, |_, window, _| window.is_window_active())
        .unwrap();
    assert!(!active);
}
