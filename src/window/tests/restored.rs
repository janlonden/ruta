//! Tests of a window that a launch restores. After a restart a terminal shows the saved text
//! with its colors, the dim line under it and the new shell's prompt below.

use super::*;
use crate::colors::Theme;
use crate::grid::GridSize;
use crate::look::{TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT};
use crate::saved::tests::{hosted, listed, terminal};
use crate::saved::{
    ReadyStart, RestoredWindow, Saved, SavedTerminal, SavedWindow, files_to_read, ready,
};
use crate::shell_host::{HostId, RunningShells, ShellId, read_terminal_files};
use crate::sidebar::SidebarState;

/// The shell host that numbered the saved shells.
const HOST: HostId = HostId(1);

/// The one window, without the sidebar, that a launch restores from saved `terminals` when the
/// shell host lists `running`, or `None` without one.
pub(super) fn restored(
    terminals: Vec<SavedTerminal>,
    home: &Path,
    running: Option<&RunningShells>,
) -> Vec<RestoredWindow> {
    let saved = Saved {
        windows: vec![SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(COLUMNS, ROWS).unwrap()),
            terminals,
            minimized: vec![],
            focused: Some(0),
            sidebar: SidebarState {
                shown: false,
                ..SidebarState::default()
            },
        }],
        shell_host: Some(HOST),
        ..Saved::default()
    };
    saved.restore(
        GridSize::new(COLUMNS, ROWS).unwrap(),
        home,
        |_| true,
        running,
    )
}

/// Opens the one window of `windows` as a screenshot window of `window_size`.
pub(super) fn open_ready(
    mut windows: Vec<RestoredWindow<ReadyStart>>,
    window_size: Size<Pixels>,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let ready = windows.remove(0);
    open_headless_with(
        window_size,
        |_| {},
        move |window, cx| RutaWindow::from_saved(sh(), ready.restored, ready.sidebar, window, cx),
    )
}

/// A screenshot window of `window_size` whose one terminal was restored from a terminal file in
/// `folder` that holds `text`, as a launch after a reboot restores it.
fn restored_window(
    folder: &Path,
    text: &[u8],
    window_size: Size<Pixels>,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let files = folder.join("terminals");
    crate::shell_host::tests::write_terminal_file(&files, HOST, ShellId(1), text, None);
    // No shell host knows the saved shell, as after a reboot.
    let windows = restored(vec![hosted(rect(0, 0, COLUMNS, ROWS), 1)], folder, None);
    let files = read_terminal_files(&files, files_to_read(&windows));
    open_ready(ready(windows, None, files), window_size)
}

#[test]
fn a_shell_that_ended_after_the_launch_listed_it_is_gone_and_its_neighbour_grows() {
    let folder = testing::folder("restored-ended");
    let half = COLUMNS / 2;
    // The shell host of the test runs no shell, so the listed one has ended.
    let running = RunningShells {
        host: HOST,
        shells: vec![listed(1)],
    };
    let terminals = vec![
        hosted(rect(0, 0, half, ROWS), 1),
        terminal(rect(half, 0, half, ROWS), &folder, None),
    ];
    let windows = restored(terminals, &folder, Some(&running));
    let (cx, window) = open_ready(
        ready(windows, Some(&running), HashMap::new()),
        size(px(480.), px(240.)),
    );
    let (terminals, focused, problem) = window
        .read_with(&cx, |this, _| {
            (
                this.arrangement().grid().terminals().collect::<Vec<_>>(),
                this.arrangement().focused(),
                this.shell_problem.clone(),
            )
        })
        .unwrap();
    assert_eq!(terminals, vec![(TerminalId(2), rect(0, 0, COLUMNS, ROWS))]);
    assert_eq!(focused, Some(TerminalId(2)));
    assert_eq!(problem, None);
}

#[test]
fn a_restored_terminal_shows_the_saved_colors_then_a_dim_line_then_the_new_prompt() {
    let folder = testing::folder("shot-restored");
    let (mut cx, window) = restored_window(
        &folder,
        b"\x1b[31mred saved text\x1b[0m\r\nplain",
        size(px(480.), px(240.)),
    );
    wait_until("the new shell's prompt", &mut cx, window, |this, cx| {
        let view = this.terminal(TerminalId(1)).unwrap().read(cx);
        let term = view.pty().term().lock();
        term.renderable_content()
            .display_iter
            .filter(|cell| cell.point.line.0 >= 3)
            .any(|cell| !cell.c.is_whitespace())
    });
    for dark in [false, true] {
        follow_appearance(&mut cx, window, appearance(dark));
        repaint(&mut cx, window);
        let image = screenshot(&mut cx, window);
        let mode = if dark { "dark" } else { "light" };
        dump(&image, &format!("restored-{mode}"));
        let theme = if dark { Theme::dark() } else { Theme::light() };

        // The text of the terminal, below the toolbar and the title row.
        let text = TOOLBAR_HEIGHT + TITLE_ROW_HEIGHT..240.0;
        let (_, red) = extent_where(&image, 0.0..480.0, text.clone(), is(theme.ansi[1]));
        let (_, gray) = extent_where(&image, 0.0..480.0, text, is(theme.ansi[8]));
        assert!(
            red.end <= gray.start,
            "{mode}: the dim line at {gray:?} isn't below the saved text at {red:?}"
        );
        let below = gray.end as f32 / SCALE..240.0;
        assert!(
            area_has(&image, 0.0..480.0, below, is(theme.foreground)),
            "{mode}: no prompt below the dim line at {gray:?}"
        );
    }
}

// A new shell used to start at 80 columns, and its narrowing at the first paint pushed the
// rows that the new wraps added into the scrollback (audit finding 0601).
#[test]
fn a_restored_terminal_shows_its_wrapped_saved_text_whole_on_the_screen() {
    let folder = testing::folder("restored-wrapped");
    let text = format!("first-line\r\n{}\r\nlast-line", "-wraps".repeat(25));
    let (mut cx, window) = restored_window(&folder, text.as_bytes(), size(px(480.), px(480.)));
    // The columns, the scrollback's lines and the text of the screen.
    let read = |this: &RutaWindow, cx: &App| {
        let view = this.terminal(TerminalId(1)).unwrap().read(cx);
        let term = view.pty().term().lock();
        let screen: String = term
            .renderable_content()
            .display_iter
            .map(|cell| cell.c)
            .collect();
        (term.columns(), term.history_size(), screen)
    };
    wait_until("the dim line", &mut cx, window, |this, cx| {
        read(this, cx).2.contains("Restored from ")
    });
    let (columns, history, screen) = window.read_with(&cx, read).unwrap();
    assert!(columns < 80, "{columns}");
    assert!(screen.starts_with("first-line"), "{screen}");
    assert_eq!(history, 0);
}
