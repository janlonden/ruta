//! Screenshot tests of a terminal that a launch after a restart restored: the saved text with
//! its colors, the dim line under it and the new shell's prompt below.

use super::*;
use crate::colors::Theme;
use crate::grid::GridSize;
use crate::look::{TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT};
use crate::preview::DiffForm;
use crate::saved::tests::hosted;
use crate::saved::{Saved, SavedWindow};
use crate::shell_host::{HostId, ShellId, file_name};
use crate::shell_host_connection::keep_restored_shells;
use crate::sidebar::SidebarState;

/// A screenshot window of `window_size` whose one terminal was restored from a terminal file in
/// `folder` that holds `text`, as a launch after a reboot restores it.
fn restored_window(
    folder: &Path,
    text: &[u8],
    window_size: Size<Pixels>,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let terminals = folder.join("terminals");
    let host = HostId(1);
    crate::shell_host::tests::write_terminal_file(&terminals, host, ShellId(1), text, None);
    let saved = Saved {
        windows: vec![SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(COLUMNS, ROWS).unwrap()),
            terminals: vec![hosted(rect(0, 0, COLUMNS, ROWS), 1)],
            minimized: vec![],
            focused: Some(0),
            sidebar: SidebarState {
                shown: false,
                ..SidebarState::default()
            },
        }],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        sidebar_width: None,
        shell_host: Some(host),
        welcome_seen: false,
    };
    // No shell host knows the saved shell, as after a reboot.
    let window = saved
        .restore(
            GridSize::new(COLUMNS, ROWS).unwrap(),
            folder,
            |_| true,
            None,
        )
        .remove(0);
    open_headless_with(
        window_size,
        |cx| {
            // The launch reads the file before it opens the window.
            let name = file_name(host, ShellId(1));
            let shell = crate::shell_host::restored_shell(&terminals, &name);
            keep_restored_shells(HashMap::from([(name, shell)]), cx);
        },
        move |window_cx, cx| {
            RutaWindow::from_saved(sh(), window.restored, window.sidebar, window_cx, cx)
        },
    )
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
