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
- `text_ellipsis_start()` and `text_ellipsis_middle()` truncate text at the start and in the middle. `Keystroke::parse` takes a `&'static str`. `ScrollWheelEvent` and `on_scroll_wheel` are deprecated names of `ScrollEvent` and `on_scroll`, and clippy's `-D warnings` fails on them.
- On X11 and Wayland the platform `prompt` returns `None`, so GPUI draws its own fallback dialog. Ruta installs `confirmation_view::install` as the prompt builder there.
- On Windows GPUI implements `open_url`, `reveal_path`, `open_with_system` and toasts, and registers the AppUserModelID under `HKCU\Software\Classes\AppUserModelId`. `appears_transparent` hides the system title bar. A release build needs `fxc.exe` from the Windows SDK. GPUI's source says Ctrl+Shift+0 can't be triggered.
- The app uses `NullHttpClient`, so GPUI itself makes no request.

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
- `Editor::appearance(false)` drops the box, border and focus ring. The gutter has its own background, `Theme::highlight_theme.style.editor_gutter_background`. `EditorState::line_number(false)` hides the numbers and is read only when the editor is made. `EditorState::row_bounds(row)` divided by the line height gives how many rows a line wraps onto.
- Kit's list stops the wheel event, so a wheel listener around `TextView` runs only beside the list. `ScrollBounce` turns a wheel line into `window.line_height()` at event time.
- Among the views Ruta draws, only Kit's diff reads `colors.muted`.

## alacritty_terminal 0.26 and vte 0.15

- vte parses neither OSC 7 nor OSC 9;9, and alacritty's `EventLoop` owns the parser, so Ruta scans the output in the reader (ADR 0005).
- The ring buffer's offset (`Storage::zero`) is private and `Grid::scroll_up` counts no lines. `history_size()` tells how much scrollback was gained until it is full. After that, Ruta can't tell how many lines dropped off.
- The Kitty keyboard protocol's push, pop and query are ignored unless `term::Config::kitty_keyboard` is on. The query is answered with whatever flags were pushed, including ones Ruta doesn't encode.
- A failed `chdir` is ignored on Unix, so a deleted folder never stops a shell there. On Windows `CreateProcessW` fails.
- The ConPTY backend needs `escape_args` in `tty::Options`, and `child_watcher().pid()`.

## Windows

- `canonicalize` gives `\\?\C:\…`, which `git worktree add` refuses.
- `Path` equality treats `/` and `\` alike, but joined paths come out mixed. Git for Windows writes a path given with `\` as it is, so Ruta hands git every path with `/` and shows every path with `\`.
- A process shows in a Toolhelp snapshot before its startup code attaches to the console, and the console sends Ctrl+C only to attached processes. A test that sends Ctrl+C waits for the program's first output.
- PowerShell's `Set-Location` doesn't change the process's working folder.
- Windows 11 has Cascadia Mono through Windows Terminal, and Microsoft Edit (`edit.exe`) since 25H2.
- A cargo `cfg(windows)` table for build dependencies matches the machine that builds, not the target, so `embed-resource` is a plain build dependency.
- Clippy in the dev profile doesn't check a release-only line such as `windows_subsystem = "windows"`.
- A folder named `windows/` makes `git log windows` ambiguous. Put `--` after revisions.

## Linux

- In the container, `RUTA_DUMP=/ruta/.scratch/<folder>` dumps frames into the checkout.
- dash prints its prompt after a command's echo when the command reaches the PTY before the prompt, so the output follows `$ ` on its line.

## macOS

- `AVCaptureDevice` permission for a program in a terminal is asked on behalf of the app, so `macos/Info.plist` declares the usage descriptions (`macos/README.md`).
- An `NSBitmapImageRep` whose `size` is in points already scales its context. `NSCursor.arrow` has an empty image in a Swift script until it calls `NSApplication.shared`.
- A `./target/debug/ruta` started with a relative path doesn't match `pkill -f <checkout>/target/debug/ruta`. Find it with `ps -axo pid,command | grep target/debug/ruta` and check its folder with `lsof -a -p <pid> -d cwd`.
- macOS kills a copy of a system program, such as `/bin/sleep` copied to a scratch folder, at its start with SIGKILL, because the copy keeps Apple's signature. `codesign --force --sign -` on the copy gives it an ad hoc signature, and it then runs. `testing::copy_sleep` does that for the window tests that need a command with a given name. Checked on 2026-12-04 on macOS 27.2.

## Claude Code in Ruta and in tests

- At startup Claude Code sends `CSI ? u` and `CSI > 0 q`. Only when the terminal answers the first does it push `CSI > 5 u` and `CSI > 4;2 m`. Without the answer, Shift+Enter arrives as `\r`.
- Claude Code turns on no mouse mode at startup, so a drag over its output selects in the terminal.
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
