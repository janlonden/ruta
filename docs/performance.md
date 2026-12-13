# Performance

This file holds Ruta's numbers, one row per release in each table. A release adds its row when it ships. A number that no one measured for a release says "not measured yet".

Measure on Jan's Mac (Apple Silicon, 12 cores). Run each measurement twice and keep the second, because the first run after a build warms the disk cache. Don't measure while another build or test run uses the cores.

## Tests

- **Test run** is the wall time of one run of the test binary, with its user and sys time: `/usr/bin/time -p <test binary>` after a warm build. `docs/rust-standards.md`, Tests, says how to find the test binary.
- **Edit to test binary** is the wall time of `cargo test --no-run` after a one-line edit in `src`, with the rest of the build warm.
- **Edit to result** is the wall time of `cargo test` after a one-line edit in `src`: the build and the run of every test binary.
- **Full check** is the wall time of `./check.sh` with all three parts and a warm build, the Linux volume included.
- **Tests** is the count that libtest's summary line reports, passed and ignored.

| Release | Test run | Edit to test binary | Edit to result | Full check | Tests |
| --- | --- | --- | --- | --- | --- |
| 0.6.1 | 22 s (107 s user, 27 s sys) | 2 to 3 s | not measured yet | not measured yet | 1,809 passed, 2 ignored |
| 0.7.0 | 12.5 to 13.0 s (52 s user, 28 s sys) | 2.3 s | 19 s | 31 s | 1,786 passed, 2 ignored |

The 0.6.1 row was measured at commit 5c1f738, seven commits after the tag `v0.6.1`. The 0.7.0 test run and test count come from alternating runs of the commits before and after ebd4b63, which reserves a terminal's shaped lines at once, while Finder used one core of the Mac. Both commits ran in 12.5 to 13.0 s. The other 0.7.0 test numbers were measured on the branch `fast-tests-review` at 9880ced before the release, while Finder used one core the whole time and the test run took 15 s (54 s user, 32 s sys). Commit 04c754b, before 8b272f4 shortened the two tests of a long command, ran in 12.7 to 13.6 s on a quieter machine earlier that day. The full check of 0.7.0 is the second of two runs, with nothing to build. The fast-tests track set two goals for 0.7.0: a test run under 5 s and an edit to a passing result under 8 s. The row misses both.

## Size

Each cell holds an archive's download size and its installed size. The download is the size of the archive that the release serves, from `ls -l`. The installed size is `du -sk` of what the archive unpacks to. A MB is 1,024 KB of 1,024 bytes, the unit of `du -sk`, so a download of 6,818,160 bytes is 6.5 MB.

| Release | `ruta-macos.tar.gz` | `ruta-macos-arm64.tar.xz` | `ruta-macos-x86_64.tar.xz` | `ruta-linux-x86_64.tar.gz` | `ruta-linux-aarch64.tar.gz` | `ruta-windows-x86_64.zip` |
| --- | --- | --- | --- | --- | --- | --- |
| 0.6.1 | 22.2 MB, 57 MB | not in the release | not in the release | 18.9 MB, installed not measured yet | 18.6 MB, installed not measured yet | 11.6 MB, installed not measured yet |
| 0.7.0 | not in the release | 5.9 MB, 20.1 MB | 6.9 MB, 20.7 MB | not measured yet | 16.5 MB, 37.4 MB | not measured yet |

0.6.1 shipped one universal macOS app, and 0.7.0 ships one app for Apple Silicon and one for Intel (`docs/adr/0014-one-macos-archive-for-each-kind-of-mac.md`). The 0.7.0 macOS numbers come from release builds of `main` at e4263c8, the code of the release before its version commit, built with `RUTA_INSTALLED` and packed by the steps of `.github/workflows/release.yml` run by hand. The Linux aarch64 numbers come from a release build of the branch `size` at e181edd, in the Linux container, and its installed size is `du -sk` on the Mac's APFS, which has 4 KB blocks as ext4 has. The Linux x86_64 and Windows releases can't be built on the Mac, so their cells wait for the release. The log of each release build prints its archive's size and the installed size, measured as in this table, except that on Windows it prints the bytes of `ruta.exe`. The goals are an Apple Silicon download of at most 8 MB, which 0.7.0 met with 5.9 MB, and an installed Apple Silicon app of at most 20 MB, which 0.7.0 missed by 104 KB with 20,584 KB.

The release profile builds the dependencies that no hot path runs with `opt-level = "s"`, and `Cargo.toml` lists the ones that stay at 3. Built without `RUTA_INSTALLED` and packed by the steps of the release workflow, that saved 0.3 MB of the Apple Silicon download (6,810,904 to 6,483,996 bytes) and 96 KB of its installed app (22,240 to 22,144 KB), and 0.5 MB of the Intel download (8,000,548 to 7,492,764 bytes) and 1.2 MB of its installed app (23,892 to 22,704 KB). The Apple Silicon binary's code (`__text`) shrank by 1.9 MB, but its table of exported symbols grew by 1.3 MB, because fewer functions are inlined.

`build.rs` links the macOS release binary without exported symbols. A Mac executable exports every global function by default, and nothing looks one up. The table of exported symbols held 18,603 names in 1,773,240 bytes of the Apple Silicon binary and 18,668 names in 1,779,424 bytes of the Intel one. Built at 867d876 without `RUTA_INSTALLED` and packed by the steps of the release workflow, that saved 0.3 MB of the Apple Silicon download (6,491,388 to 6,137,980 bytes) and 1.7 MB of its installed app (22,176 to 20,440 KB), and 0.3 MB of the Intel download (7,502,160 to 7,137,100 bytes) and 1.7 MB of its installed app (22,720 to 20,968 KB). The installed Apple Silicon app is now under the goal of 20 MB (20,480 KB).

The release builds with `RUTA_INSTALLED`, which links in the update check. At 206678f, built that way and packed by the steps of the release workflow, the Apple Silicon app is 20,472 KB (6,150,056 bytes to download) and the Intel app 21,008 KB (7,150,304 bytes). Built at 206678f without `RUTA_INSTALLED`, the Apple Silicon app is 20,440 KB and the Intel app 20,972 KB, so the update check adds 32 KB and 36 KB. The Intel app grew by 4 KB between 867d876 and 206678f. The budgets of the two macOS archives in `release.yml` hold each download to 8 MB and each installed app to 21 MB. The Apple Silicon app's budget is the goal plus 1 MB, because the app is only 8 KB under the goal, and a budget of 20 MB would fail a release for a few KB of new code. The Intel app's budget is its size rounded up to the next whole MB.

The competitors' official archives for macOS, measured with `du -sk` after unpacking. These are their latest releases on 2026-12-10, and every app is universal (x86_64 and arm64).

| App | Version | Download | Installed .app |
| --- | --- | --- | --- |
| Alacritty | 0.17.0 | 5.9 MB dmg | 14 MB |
| Ghostty | 1.4.0 | 32.5 MB dmg | 67 MB |
| iTerm2 | 3.7.9 | 74.5 MB zip | 275 MB |
| Kitty | 0.51.1 | 77.2 MB dmg | 247 MB |
| WezTerm | 20240203-110809-5046fc22 | 98.2 MB zip | 254 MB |
| Warp | 0.2026.12.02.08.21.stable_02 | 327.5 MB dmg | 882 MB |

## Speed

These numbers come from a release build. `./bench.sh` measures numbers 1 and 3 to 6 on the Mac. It builds the release binary, launches Ruta once to warm the disk cache, runs each measurement three times and prints the median of each, and a line with the values of each run. It takes about 10 minutes, and it opens windows that take the focus, so don't type while it runs.

Each launch of the bench gets a `HOME` of its own in a folder under `/tmp`, with `XDG_CONFIG_HOME` and `XDG_STATE_HOME` in it, so its config file, saved windows, terminal files and the socket of its shell host never meet those of the Ruta you run. The folder is under `/tmp` because macOS allows a socket path of 104 bytes. The bench writes saved windows with one window of 1,200 by 800 pixels at a fixed place and without the sidebar, so a launch restores it and shows no welcome. Its config file sets `shell` and turns off the update check. The bench ends its Ruta, the shell host and their shells by the process ids that it started, and deletes the folder. The drag test of number 6 runs with `TMPDIR` in that folder, so the test's folder goes with it.

The bench may write one file outside its folder: `~/Library/Preferences/ruta.plist`, with the one key `NSAutoFillHeuristicControllerEnabled`. The bench runs the bare binary, which has no bundle id, so GPUI's `will_finish_launching` writes that key to the preferences domain `ruta` through cfprefsd, which ignores `HOME` and `CFFIXED_USER_HOME`. The Ruta that you run has the domain `io.github.janlonden.ruta`, which the bench doesn't touch.

With `RUTA_BENCH` set to the path of a file, the app writes the end of its first frame to that file, in seconds since the epoch, and then the time of each frame in milliseconds. A frame's time runs from the start of the window's render to the first task that the main thread runs after the frame. GPUI draws and presents the whole frame first, so the time includes the present. Without the variable the app writes nothing.

1. **Launch** is the time from a cold launch to the start of the first shell, with one terminal. The bench takes the time just before it starts the process, and no shell host runs for the new `HOME`, so the launch starts one. The terminal's shell is a script that writes its start time to a file and then becomes `/bin/zsh`. The competitors' table below measures launch the same way, because neither Ghostty nor Alacritty writes a first frame. The bench prints a second launch, the time to the end of the first frame, because a change to the window shows there first. The 0.6.1 row has only the launch to the first frame, which the bench printed as Launch when it was measured.
2. **Latency** is the time from a key press to its pixel. It needs a camera or a tool such as Typometer, so it is measured by hand, as `.scratch/checks-by-hand/issues/02-key-to-pixel-latency.md` says.
3. **Throughput** is the time to `cat` a 100 MB file of text in one terminal. The terminal's shell is a script that waits 2 s, then takes the time around `cat` of 100 MB of lines of 100 bytes, and writes it to a file. The time ends when `cat` has written its last byte to the terminal.
4. **Idle CPU** is the CPU of the app and its shell host together with 8 terminals open at their prompts, as a percent of one core averaged over 60 s. The terminals run `/bin/zsh` in two columns of four. The bench waits 10 s after the first frame, then reads the CPU time of the two processes from `ps` at the start and at the end of 60 s. It prints a second line of number 4, measured the same way with `cursor.blink = true` in the config file, because the cursor doesn't blink by default and each phase of the blink draws a frame every 530 ms. The cursor blinks only in the focused terminal and only while the window draws frames, so the second line needs the screen unlocked and the window visible.
5. **Memory per terminal** is the resident memory of the app and the shell host with 8 terminals, minus that with 1, divided by 7. The bench reads it from `ps` 10 s after the first frame of each launch. A MB is 1,024 KB.
6. **Frame time** is the time of a frame while an edge is dragged across the grid with 8 terminals, the median of every frame of the drag. The window test `dragging_an_edge_across_eight_terminals_records_a_frame_for_each_cell_that_it_moves` in `src/window/tests/bench.rs` drives the drag in a release build, and the bench reads the frame times that it prints. The test fills two columns of four terminals with a screen of colored text each, and drags the edge between the columns from the middle to the left side's smallest width, to the right side's and back, half a cell a step. It runs in GPUI's test platform, because macOS drops the mouse events that a process posts without the Accessibility permission, and the terminal that runs the bench doesn't have it. The test platform lays out and paints with the real text system but presents no frame, so this number leaves out the GPU's work. It is not comparable with an app's frame time on screen.

| Release | Launch to the first shell | Launch to the first frame | Latency | Throughput | Idle CPU | Memory per terminal | Frame time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0.6.1 | not measured yet | 169 ms | not measured yet | 1.04 s | 0.15 % | -0.2 MB | 0.55 ms |
| 0.7.0 before the speed track | 115 ms, from the competitors' table | 167 ms | not measured yet | 1.04 s | 0.15 % | -0.2 MB | 0.55 ms |

The 0.6.1 row was measured with `bench.sh` on the tag `v0.6.1` with the commit that added the bench applied on top, in a separate worktree, right before the 0.7.0 row, because 0.6.1 has no `RUTA_BENCH` and no test that drags the edge. The 0.7.0 row before the speed track was measured with `bench.sh` on the code before the speed track changed any, when the bench measured launch only to the first frame. Its launch to the first shell comes from the competitors' table, which measured the same code with the method that `bench.sh` uses now. In every row the memory per terminal is below zero, because one terminal on the whole grid holds about as many character cells as eight terminals that share it, and a terminal at its prompt has no scrollback yet. What a terminal costs beyond its character cells is smaller than the difference between two launches.

The speed track changes the code of the row "0.7.0 before the speed track", and the 0.7.0 row gets the numbers of `bench.sh` when 0.7.0 ships. Each change was measured by runs that alternate the code before and after it. With every change of the track so far, the numbers are these:

- Launch: 133.5 ms to the first shell (122 to 146 ms) and 175 ms to the first frame (131 to 200 ms), the median of 18 launches. One run of `bench.sh` with the shell host's output on a thread of its own measured 129 ms and 176 ms, with runs of 118 to 137 ms, so the launch changed by less than the spread of one bench.
- Throughput: 0.544 s, the median of 16 runs (0.512 to 0.558 s). The shell host reads a shell's PTY on one thread and parses its output on another.
- Idle CPU: 0.05 %, the median of 3 runs (0.03 to 0.08 %). The window's status poll and its folder poll rest while every shell waits at its prompt (`docs/design.md`, "Titles and marks" and "Sidebar"). AppKit and the run loop alone cost 0.02 to 0.03 % with the screen unlocked.
- Idle CPU with `cursor.blink = true`: 0.63 %, from 0.72 % before the window reused the paint of a terminal, the median of 5 alternating runs each. A frame reuses the last paint of each terminal whose view didn't notify and whose bounds stayed, so a phase of the blink paints the focused terminal alone. The median time of a frame of the blink fell from 1.90 to 1.32 ms.
- Frame time: 0.33 ms, from 0.52 ms before the window reused the paint of a terminal, the median of 10 runs each. An edge moves only the terminals that must move with it for all of them to stay rectangles (`Grid::move_edge`). In two columns of four whose rows line up, those are the 2 terminals of the dragged row, so the other 6 keep their bounds and reuse their last paint in each frame. Before that, a terminal's shaped lines were reserved at once rather than grown, which took the frame time from 0.542 to 0.524 ms, because a shaped line holds about 3 KB inline and each growth copied every line.

### Ruta beside Ghostty and Alacritty

Ghostty and Alacritty were measured once, on 2026-12-10, with Ruta in the same table so the three compare. Each competitor is its latest official release for macOS, run from a copy outside `/Applications`. Ruta is a release build of the code of the row "0.7.0 before the speed track". The Mac has an Apple M6 with 12 cores and macOS 27.2.1. A script followed the method of `bench.sh` wherever the app allowed it: a `HOME` of its own for each launch under `/tmp`, a config file whose command runs the measuring script, one window of about 1,200 by 800 points at the same place, a launch that warms the disk cache, and the median of three runs.

| App | Version | 8 shells as | Launch | Latency | Throughput | Idle CPU | Memory per terminal | Resident with 1 terminal | Terminal size, 1 shell and each of 8 | Frame time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ruta | 0.7.0 before the speed track | 8 terminals on one window's grid, two columns of four | 115 ms | by hand | 1.04 s | 0.15 % | -0.2 MB | 118 MB | 156 x 39, 76 x 7 | by hand |
| Ghostty | 1.4.0 | 8 tabs in one window | 118 ms | by hand | 0.39 s | 0.23 % | 6.1 MB | 120 MB | 148 x 45, 148 x 42 | by hand |
| Ghostty | 1.4.0 | 8 splits in one window, two columns of four | 118 ms | by hand | 0.39 s | 0.18 % | 7.2 MB | 120 MB | 148 x 45, 73 x 11 | by hand |
| Alacritty | 0.17.0 | 8 windows | 129 ms | by hand | 1.07 s | 0.02 % | 4.7 MB | 101 MB | 184 x 59, 184 x 59 | no splits |

A terminal size is columns by rows. The two Ghostty rows share their launch, throughput and 1-terminal numbers, because only the 8 shells differ.

- **Launch** is the time from the start of the process to the start time that the script in the first shell writes, because neither competitor writes a first-frame time. `bench.sh` measures Ruta's launch the same way, as the column "Launch to the first shell" of the table above. Ghostty on macOS starts every command through `/usr/bin/login` and `bash`, and its time includes them.
- **Latency** and **Frame time** are measured by hand, as `.scratch/checks-by-hand/issues/02-key-to-pixel-latency.md` and `03-frame-time-while-dragging-an-edge.md` say. Ruta's frame time from `bench.sh` comes from the test platform and doesn't compare with an app on screen, and no script from this machine's terminals can drag an edge in a real window. Alacritty has no splits, so it has no edge to drag.
- **Throughput** is the bench's: the terminal's shell is a script that waits 2 s, then takes the time around `cat` of 100 MB of lines of 100 bytes.
- **Idle CPU** and **Memory per terminal** are the bench's, with the 8 shells of the column "8 shells as" at a zsh prompt. They count Ruta's app and shell host, and Ghostty's and Alacritty's one process. No row counts the shells. The first shell made the other 7: Ghostty's through its AppleScript commands `new tab` and `split`, with the action `equalize_splits` at the end, and Alacritty's with `alacritty msg create-window`. Ghostty accepts the AppleScript from its own shell only when LaunchServices started it, so its launches with 1 and with 8 shells for these two columns used `open -n`, and its launch time comes from a direct start as the others'.
- **Resident with 1 terminal** is the resident memory that Memory per terminal subtracts, for scale.
- Each app keeps its defaults apart from the window and the command: Ghostty blinks the cursor, and Ruta and Alacritty don't. Ghostty's copy had a bundle id of its own, because Ghostty writes its preferences to the real `~/Library/Preferences` even when `HOME` and `CFFIXED_USER_HOME` point elsewhere.
