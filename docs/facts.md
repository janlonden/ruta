# Facts about the libraries and platforms

Behavior of GPUI, GPUI Kit, alacritty_terminal, the three platforms and Claude Code that Ruta's code and tests depend on, and that their docs don't state. Each fact was true for the versions in `Cargo.lock` when it was written. When a fact turns out wrong, fix it here.

## GPUI (gpui-pre 0.3.15)

- GPUI sends a modifier change only to the view that has the keyboard. A listener on an element inside the view never fires, so the link listener sits on the terminal view's `div`.
- `on_focus` listeners run only while the window is active.
- `on_boxed_action` hands its listener the action it was registered with, not the one dispatched. Commands with a value (focus, swap, resize, restore) therefore have typed listeners.
- `Context::observe_global_in` rebuilds a view when a global changes. `div().capture_key_down(..)` gets a key before a child such as Kit's editor does.
- `BackgroundExecutor::timer` stops while the machine sleeps (macOS: `dispatch_after` on `mach_absolute_time`, Linux: a calloop timer on `CLOCK_MONOTONIC`). A long wait wakes often and compares `SystemTime`. Nobody has checked the Windows timer.
- `cx.set_restart_path` and `cx.restart()` restart the app. On Linux `current_exe()` reads `... (deleted)` once the file is replaced, so Ruta records the path at launch. On macOS GPUI runs `open <Ruta.app>` without `-n` after the old process exits.
- `window.use_asset::<ImgResourceLoader>` gives the decode that `img()` draws from. GPUI rasterizes an SVG at `SMOOTH_SVG_SCALE_FACTOR` times its size, and snaps an image's edges to device pixels while it keeps the aspect ratio. A very wide image's drawn width moves by many pixels with one pixel of height.
- GPUI keeps the decode of an image file by its path until `App::remove_asset::<ImgResourceLoader>` drops it, so `img()` shows a file that changed on disk only after that. The decode's texture stays in the window's atlas until `App::drop_image`.
- `text_ellipsis_start()` and `text_ellipsis_middle()` truncate text at the start and in the middle. `Keystroke::parse` takes a `&'static str`. `ScrollWheelEvent` and `on_scroll_wheel` are deprecated names of `ScrollEvent` and `on_scroll`, and clippy's `-D warnings` fails on them.
- On X11 and Wayland the platform `prompt` returns `None`, so GPUI draws its own fallback dialog. Ruta installs `confirmation_view::install` as the prompt builder there.
- On Windows GPUI implements `open_url`, `reveal_path`, `open_with_system` and toasts, and registers the AppUserModelID under `HKCU\Software\Classes\AppUserModelId`. `appears_transparent` hides the system title bar. A release build needs `fxc.exe` from the Windows SDK. GPUI's source says Ctrl+Shift+0 can't be triggered.
- The app uses `NullHttpClient`, so GPUI itself makes no request.
- `App::shutdown` calls each `on_app_quit` handler before it clears the windows, so the synchronous part of a handler runs while every window and view is alive, and a view that a quit drops is dropped after it.
- `on_reopen`, the Dock icon click of a running macOS app, is a method of `Application` and not of `App`, so `main.rs` registers it before `run`.

## GPUI's test platform

- Window tests wait at most 5 s of wall-clock time. With several cargo builds on the machine, a window test can fail once and pass on the next run.
- In a window test, the arrangement follows a click only after `window.activate_window()`.
- `render_to_image` captures the last painted frame. Call the `repaint` helper in `src/window/tests.rs` before a capture (`wait_until` calls it).
- `simulate_window_scale_factor_change` captures at 1x. A screenshot probe can write content straight into the alacritty `Term` with a vte `Processor`, without a shell.
- `HeadlessAppContext` has no `debug_bounds`, and the `TestAppContext` of `#[gpui::test]` lays out with `NoopTextSystem`, so its text widths are wrong. `TestAppContext::build_with_text_system(TestDispatcher::new(0), None, crate::test_text_system())` gives real text widths and `debug_bounds` (`src/window/tests/toolbar.rs`).
- `VisualTestContext::debug_bounds` takes a `&'static str`, so a selector built at runtime needs `Box::leak`.
- `open_url` records the URL, and `VisualTestContext::opened_url()` returns it. `reveal_path` and `open_with_system` panic, so Ruta records those in the `Handoffs` global. `cursor_style()` is `pub(crate)`, so no test checks the pointer.
- `FakeHttpClient` counts requests.
- `get_menus` returns `Some` of an empty list until `set_menus` runs.
- A prompt of the default builder is queued. `pending_prompt()` returns its message and detail, and `simulate_prompt_answer(label)` answers it. After `confirmation_view::install` the prompt is drawn in the window, and `window.has_active_prompt()` says whether it is open.
- `cx.executor().advance_clock(..)` followed by `run_until_parked` drives a timer.
- `App::prompt_for_paths` is queued, so a test needs no fake of the folder dialog. `did_prompt_for_paths()` says whether a dialog waits, and `simulate_path_prompt_response` answers it with the paths, or with `None` for Cancel. The answer reaches the app after `run_until_parked`.
- `App::quit` does nothing on the test platform, so `on_app_quit` handlers run only from `TestAppContext::quit` and the test's teardown. `VisualTestContext::simulate_close` calls the window's should-close handler and returns its answer, and doesn't remove the window.
- A `#[gpui::test]` function with two `TestAppContext` arguments gets two apps on one executor, which can stand for a quit and a new launch.
- On Windows `current_headless_renderer` returns `None` and `DirectWriteTextSystem` is `pub(crate)`, so screenshot tests can't run there.

## GPUI Kit (gpui-component and gpui-base 0.12.0)

- `TextView::markdown(id, text)` renders Markdown, with `selectable`, `on_link_click`, `link_tooltip`, `image_source` and an opt-in frontmatter plugin. Ruta uses gpui-base directly as `gpui_kit::base::text`, because the wrapper can't set the heading weight.
- Rendered Markdown takes its body font and size from the element around `TextView`. Code blocks and inline code keep the theme's mono font.
- Kit replaces a `mono_font_family` equal to its platform default ("DejaVu Sans Mono" on Linux, "Consolas" on Windows) with a guess it makes once per process from the first app's font list. The test platform lists no fonts, so in tests the guess is `.SystemUIFont`, and a test that measures Kit's mono text can fail only when tests run in parallel. Ruta's Markdown style names the font for code. Kit's diff view and editor still read `mono_font_family`.
- `TextView` draws images with no fallback and passes only the URL to `image_source`. Ruta shows alt text through an inline `MarkdownPlugin` on `Image` and `ImageReference` nodes.
- Without an `on_link_click` handler a click calls `cx.open_url`. The handler runs for every mouse button. `link_tooltip` has no hover delay.
- Kit parses a file up to 4 KB on the main thread, so a plugin's `parse` must do no I/O. Kit reads the plugins when the view is made. A plugin can't replace one task item, so `src/markdown_view/tasks.rs` takes over every list that holds a task.
- `TextViewStyle::with_heading` takes a whole `StyleRefinement`, applied after Kit's own gaps, so `pt` and `pb` replace them. `with_inline_code` falls back to the code background when its background is `None`.
- A table's body gets the theme's `surface` color. A table loses every line with `with_table(bg, rounded, border_0)`, `with_border` in the table's color, and transparent borders in `with_table_cell` and `with_table_head`.
- `code_block_actions` puts an element in a code block's top right corner in place of the language label, and the block loses its extra top padding.
- Kit's `TextViewState` resets its list, and with it the scroll, in its render when the number of blocks changed other than by an append, and a new state does so once its first parse lands. A file up to 4 KB is parsed at once and a larger one in the background. A `ListState::scroll_to` in the prepaint of an element before the text view outlasts the reset, because every element is laid out before any is prepainted.
- `EditorState::set_value` scrolls to the top and puts the cursor at the start. `set_scroll_offset` afterwards applies after the next layout.
- `Editor::appearance(false)` drops the box, border and focus ring. The gutter has its own background, `Theme::highlight_theme.style.editor_gutter_background`. `EditorState::line_number(false)` hides the numbers and is read only when the editor is made. `EditorState::row_bounds(row)` divided by the line height gives how many rows a line wraps onto.
- Kit's list stops the wheel event, so a wheel listener around `TextView` runs only beside the list. `ScrollBounce` turns a wheel line into `window.line_height()` at event time.
- Among the views Ruta draws, only Kit's diff reads `colors.muted`.

## alacritty_terminal 0.26 and vte 0.15

- vte parses neither OSC 7 nor OSC 9;9, and alacritty's `EventLoop` owns the parser, so Ruta scans the output in the reader (ADR 0005).
- The ring buffer's offset (`Storage::zero`) is private and `Grid::scroll_up` counts no lines. `history_size()` tells how much scrollback was gained until it is full. After that, Ruta can't tell how many lines dropped off.
- The Kitty keyboard protocol's push, pop and query are ignored unless `term::Config::kitty_keyboard` is on. The query is answered with whatever flags were pushed, including ones Ruta doesn't encode.
- A failed `chdir` is ignored on Unix, so a deleted folder never stops a shell there. On Windows `CreateProcessW` fails.
- When the shell's program doesn't exist, `tty::new` on Unix fails with "Failed to spawn command '<program>': No such file or directory". On Windows it fails with only the system's error, "The system cannot find the file specified. (os error 2)", which doesn't name the program (CI's windows-latest runner, 2026-12-05). `pty::hosted::spawn` adds the program to the error.
- The ConPTY backend needs `escape_args` in `tty::Options`, and `child_watcher().pid()`.
- `Term` answers these queries with `Event::PtyWrite`: DA1 (`CSI c`, `CSI 0 c`, `ESC Z`) with `CSI ? 6 c`, DA2 (`CSI > c`) with `CSI > 0 ; 2600 ; 1 c`, `CSI 5 n` with `CSI 0 n`, the cursor position `CSI 6 n` with `CSI <line> ; <column> R`, DECRQM (`CSI <mode> $ p` and `CSI ? <mode> $ p`) with `CSI [?] <mode> ; <state> $ y`, the Kitty keyboard query `CSI ? u` with `CSI ? <flags> u` (only with `kitty_keyboard` on), and `CSI 18 t` with `CSI 8 ; <lines> ; <columns> t`. Three more reach the listener as events that the window answers by writing: OSC 4, 10, 11 and 12 with `?` as `ColorRequest`, `CSI 14 t` as `TextAreaSizeRequest`, and OSC 52 with `?` as `ClipboardLoad`, which the default `Osc52::OnlyCopy` never sends. XTVERSION (`CSI > q`), the modifyOtherKeys query (`CSI ? 4 m`), DCS requests such as XTGETTCAP and DECRQSS, and unknown OSCs get no reply. `Processor::advance` sends every reply before it returns. The shell host drops these events of its `Term`, and the window writes those of its own `Term` to the shell.
- A replay of 4 MiB of Claude Code output into a new `Term`, in 64 KiB `advance` calls, takes 11 ms in a release build on an Apple M6, and 4 MiB of colored log lines takes 14 ms, at 100×30 and at 200×60 alike.
- Dropping a `tty::Pty` on Unix sends SIGHUP to the shell and waits for it to exit. `on_resize` calls `die!`, which exits the process, when `TIOCSWINSZ` fails. `tty::new` makes the master non-blocking. `register` puts the master under key 0 and the pipe of SIGCHLD under key 1, and the constants with those names are `pub(crate)`. Code that serves a `tty::Pty` without alacritty's `EventLoop`, as the shell host does, polls both keys, reads until `WouldBlock`, and after `next_child_event` gives `Exited` reads once more for the last output.
- `Processor` holds back the bytes after `CSI ? 2026 h` until `CSI ? 2026 l`, 2 MiB, or a 150 ms timeout that only its owner can act on (`sync_timeout()`, `stop_sync()`). alacritty's `EventLoop` does that. Code that feeds a `Term` itself has to, as the shell host and the window's connection do, or the bytes of an update that never ends stay hidden.
- alacritty's `Term` keeps the alternate screen's other grid private and shows it only after `swap_alt`. A swap into the alternate screen clears it and moves its cursor, so the shell host copies the alternate grid before it reads the normal one and puts the copy back. The scrolling region, the tab stops, the active character set, the title and the title stack are private too, so the shell host takes the title from `Event::Title`. OSC 4 sets only the palette's 256 colors, because vte reads the index as a `u8`, and OSC 10, 11 and 12 set the foreground, the background and the cursor.
- Clearing or scrolling in a line gives its cells the background of the cursor's attributes, so a writer that rebuilds a screen resets the background before a line break.
- In a release build on an Apple M6, the shell host's `Term` parses 1 MiB of Claude Code's alternate screen output (1,073,936 bytes, captured on 2026-12-04 in `.scratch/notes/proto-shell-host/capture/out-alt` of the checkout) in 5.2 ms, and 1.3 MB of its normal-screen output in 4.1 ms, in 1 KiB `advance` calls at 120×36. The shell host's process takes 7 ms of CPU per MB while a shell runs `cat` on those captures with no window connected, the PTY's reads included (`ps -o time` over ten runs of each, 2026-12-07).
- A `Term` of 120×36 with its 10,000 lines of scrollback full takes about 32 MiB, because each line holds a 24-byte cell for every column. The shell host's process had an RSS of 334 MiB with ten such shells, against 15 MiB with ten idle shells and 11 MiB with none, in a release build on an Apple M6 (2026-12-07). The window's terminals hold the same again. The state that rebuilds one such terminal of short colored lines is 0.9 MB and takes 17 ms to build.

## Windows

- `canonicalize` gives `\\?\C:\…`, which `git worktree add` refuses.
- `Path` equality treats `/` and `\` alike, but joined paths come out mixed. Git for Windows writes a path given with `\` as it is, so Ruta hands git every path with `/` and shows every path with `\`.
- A process shows in a Toolhelp snapshot before its startup code attaches to the console, and the console sends Ctrl+C only to attached processes. A test that sends Ctrl+C waits for the program's first output.
- PowerShell's `Set-Location` doesn't change the process's working folder.
- Windows 11 has Cascadia Mono through Windows Terminal, and Microsoft Edit (`edit.exe`) since 25H2.
- A cargo `cfg(windows)` table for build dependencies matches the machine that builds, not the target, so `embed-resource` is a plain build dependency.
- Clippy in the dev profile doesn't check a release-only line such as `windows_subsystem = "windows"`.
- A folder named `windows/` makes `git log windows` ambiguous. Put `--` after revisions.
- A pseudoconsole (`HPCON`) points into the memory of the process that called `CreatePseudoConsole`, at three handles: a signal pipe, the `\Reference` handle and the conhost process (`src/winconpty/winconpty.h` in microsoft/terminal). conhost closes the session, as if the console window were closed, when the signal pipe breaks, which happens when that process calls `ClosePseudoConsole` or exits (`src/host/PtySignalInputThread.cpp`). So the process that creates a pseudoconsole owns it for its whole life and can't hand it to another. alacritty's `tty::new` creates it in the calling process and starts the shell with `CreateProcessW` and only `EXTENDED_STARTUPINFO_PRESENT` and `CREATE_UNICODE_ENVIRONMENT`.
- Without `FILE_FLAG_OVERLAPPED`, the system serializes the reads and writes of a file or pipe handle (`CreateFileW`, https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew), so a thread that waits in `ReadFile` holds up a `WriteFile` from another thread. The shell host's pipe uses overlapped I/O on both ends for that reason.
- A process started with `CREATE_NEW_PROCESS_GROUP` ignores Ctrl+C, and the processes it starts inherit that (https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags). The shell host calls `SetConsoleCtrlHandler(NULL, FALSE)` before it starts a shell.
- Windows ends no child process when its parent exits (https://learn.microsoft.com/en-us/windows/win32/procthread/terminating-a-process). A process in a job with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` ends when the last handle to the job closes, and the processes it starts join the job unless the job allows breakaway (https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects).

## Linux

- In the container, `RUTA_DUMP=/ruta/.scratch/<folder>` dumps frames into the checkout.
- dash prints its prompt after a command's echo when the command reaches the PTY before the prompt, so the output follows `$ ` on its line.
- Field 8 of `/proc/<pid>/stat`, `tpgid`, is the foreground process group of the process's terminal, and any process can read it. For a shell's pid it gives the same group as `tcgetpgrp` on the PTY's master, for an idle shell, a command, a pipeline, a job in the background and a shell replaced by `exec`. Once the shell has exited and not been reaped it reads `-1`, with state `Z`. A process without the PTY's file can therefore tell a shell's foreground command from the shell's pid alone.

## macOS

- `AVCaptureDevice` permission for a program in a terminal is asked on behalf of the app, so `macos/Info.plist` declares the usage descriptions (`macos/README.md`).
- An `NSBitmapImageRep` whose `size` is in points already scales its context. `NSCursor.arrow` has an empty image in a Swift script until it calls `NSApplication.shared`.
- `proc_pidinfo` with `PROC_PIDTBSDINFO` gives a process's `e_tpgid`, the foreground process group of its terminal, for any process of the same user. For a shell's pid it gives the same group as `tcgetpgrp` on the PTY's master, in a process that doesn't have the master. `PROC_PIDT_SHORTBSDINFO` lacks the field. Once the shell has exited, the call fails with `ESRCH`.
- A Unix socket's path is at most 104 bytes (`sun_path`), against 108 on Linux. The shell host's socket in `~/Library/Application Support/ruta/shell-hosts/` takes 62 bytes after the home folder.
- A `./target/debug/ruta` started with a relative path doesn't match `pkill -f <checkout>/target/debug/ruta`. Find it with `ps -axo pid,command | grep target/debug/ruta` and check its folder with `lsof -a -p <pid> -d cwd`.
- macOS kills a copy of a system program, such as `/bin/sleep` copied to a scratch folder, at its start with SIGKILL, because the copy keeps Apple's signature. `codesign --force --sign -` on the copy gives it an ad hoc signature, and it then runs. Checked on 2026-12-04 on macOS 27.2. The window tests that need a command with a given name run a program that `testing::install_sleep` builds with `cc`, which the linker signs ad hoc.
- macOS kills a program at its start with SIGKILL ("Code Signature Invalid" in its crash report) when its file was written over in place while a process ran from it, even with the same bytes. Every later start of that file is killed too, after the old process has ended, and `codesign -v` still passes. A file removed first and copied anew runs. `std::fs::copy` onto an existing file writes over it in place. Checked on 2026-12-05 on macOS 27.2.
- An open of a PTY (`posix_openpt`, and so `openpty` and alacritty's `tty::new`) fails now and then with errno -6 while other threads or processes open PTYs at the same time. A C loop of 30000 opens in each of 8 processes at once failed about 35 times, and one process alone never. -6 is the kernel's own `EREDRIVEOPEN`, which asks for the open again, and the next open succeeds. Checked on 2026-12-05 on macOS 27.2.
- A process that exits while its PTY holds output that no one has read stays in its exit (`ps` shows `?Es`) for as long as the PTY's master is open, over a minute in a check, even for two bytes of output. A shell that gets SIGHUP after `printf hi` hangs like that, and alacritty's `Drop` for `tty::Pty` sends SIGHUP and waits for the shell before it closes the master. Closing the master ends the wait. Checked on 2026-12-05 on macOS 27.2.
- `/bin/sleep` on macOS 27.2 has the slices `x86_64`, `arm64e` and `arm64e.x1`, and an ad hoc signed copy runs as `arm64e.x1` on Apple Silicon. A copy with only the `x86_64` slice doesn't start on a Mac without Rosetta, and the shell prints "bad CPU type in executable". The bell tests that ran an ad hoc signed copy of `/bin/sleep` passed on macOS 27.2 and timed out on CI's macos-15 runner. Why the copy failed there is not checked. Checked on 2026-12-05.

## Claude Code in Ruta and in tests

- At startup Claude Code sends `CSI ? u` and `CSI > 0 q`. Only when the terminal answers the first does it push `CSI > 5 u` and `CSI > 4;2 m`. Without the answer, Shift+Enter arrives as `\r`.
- Claude Code 2.1.336, captured on 2026-12-04, draws on the alternate screen (`CSI ? 1049 h`) and turns on the mouse modes 1000, 1002, 1003 and 1006 at startup, so a drag goes to Claude Code. With `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1` it draws in the normal screen and turns on no mouse mode, so a drag over its output selects in the terminal. Both also turn on bracketed paste, focus reports (`CSI ? 1004 h`) and `CSI ? 2031 h`, and send the queries `CSI > 0 q`, `CSI ? u`, `OSC 7501 ; ?` and `CSI c` at startup and no query after that.
- On the alternate screen Claude Code moves the cursor with `CSI H` and `CSI <n> B` and writes no line feed. A capture of 15 minutes and 1 MiB had none. The normal-screen renderer wrote a line feed every 1.4 KB or less. Each writes about 1 KB a second while it works, so 4 MiB is about an hour of work.
- After a SIGWINCH both renderers repaint the whole screen (the alternate screen one with `CSI 2 J`) and send bracketed paste, the Kitty keyboard pop and push `CSI < u` and `CSI > 5 u`, `CSI > 4 ; 2 m` and the mouse modes again, but not `CSI ? 1049 h` or `CSI ? 1004 h`. The kernel sends SIGWINCH only when the size changes, on macOS and on Linux.
- A replay into a new terminal that starts after Claude Code's last full repaint shows only what it redrew since. On the alternate screen that is scattered cells of the conversation and no input box. The replayed terminal also lacks every mode set before the replay's start. A SIGWINCH after the replay gives the same screen as a replay of the whole session, and every mode but the alternate screen and focus reports. Outside the alternate screen, `Term` moves the screen into the scrollback at each `CSI 2 J`, so each repaint of the alternate screen renderer adds a screen of scrollback.
- It refuses to start while a parent session's `CLAUDECODE` and `CLAUDE_CODE_*` variables are set.
- With another `HOME` it finds no login, because `security` looks for the login keychain under `$HOME/Library/Keychains`. A link to the real folder and a copy of `~/.claude.json` with the repo marked trusted are enough. The scratch `HOME` must be the resolved path (`pwd -P`), or the toolbar shows `/private/var/...`.
- `--disallowedTools Bash` swallows the prompt after it. Write `--disallowedTools=Bash`.
- A hook runs without a controlling terminal, so `printf '\a' > /dev/tty` fails with "Device not configured".
- In Claude Code 2.1.336, `preferredNotifChannel` takes `auto`, `terminal_bell`, `iterm2`, `iterm2_with_bell`, `kitty`, `ghostty` and `notifications_disabled`. `auto` picks a channel from the terminal's name and its XTVERSION reply, and only Apple Terminal, iTerm2, Kitty and Ghostty get one. Ruta gets none. No environment variable sets the channel, and the `claude config` subcommand is gone, so only the key in `settings.json` or `/config` in a session sets it.
- On macOS Ruta's process lookup (`group_command_name` in `src/process.rs`) names Claude Code by its version, such as `2.1.336`, and not `claude`. The kernel's short name is the file name of the program, and `~/.local/bin/claude` links to `~/.local/share/claude/versions/2.1.336`. `ps -o comm` shows `claude`. A session started before an update keeps its old version, such as `2.1.335`. Checked on 2026-12-04 with Claude Code 2.1.335 and 2.1.336. Linux and Windows are not checked.
- Claude Code's docs say it watches its settings files and applies most edits to a running session, and they list the keys it reads only at start, such as `model` and `effortLevel` (https://code.claude.com/docs/en/settings.md, "When edits take effect"). `preferredNotifChannel` is not in that list, but no one has checked that a running session rings the bell after Ruta writes the key. Its entry in https://code.claude.com/docs/en/settings-reference.md also says Claude Code reads a value that older versions left in `~/.claude.json`.
- A Notification hook can print JSON with a `terminalSequence` field, and Claude Code writes that sequence to the terminal (https://code.claude.com/docs/en/hooks.md). A plugin can ship such a hook.

## Tools and distribution

- ffmpeg writes every frame of a GIF with transparent pixels whole, so a GIF with transparent corners is about ten times larger.
- notify 9's `Error` has a private `user_data`, so a test can't build one with struct-update syntax.
- Homebrew quarantines every cask download, deprecated `--no-quarantine`, and since 5.0.0 refuses casks that fail Gatekeeper. An ad-hoc signed Ruta that Apple hasn't notarized fails it. homebrew/core takes no formula whose main output is a `.app` (https://docs.brew.sh/Acceptable-Casks, https://docs.brew.sh/Acceptable-Formulae).
- GitHub has no API for a repo's social preview. It is uploaded under Settings.
