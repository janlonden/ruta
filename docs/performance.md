# Performance

This file holds Ruta's numbers, one row per release in each table. A release adds its row when it ships. A number that no one measured for a release says "not measured yet".

Measure on Jan's Mac (Apple Silicon, 12 cores). Run each measurement twice and keep the second, because the first run after a build warms the disk cache. Don't measure while another build or test run uses the cores.

## Tests

- **Test run** is the wall time of one run of the test binary, with its user and sys time: `/usr/bin/time -p <test binary>` after a warm build. `docs/rust-standards.md`, Tests, says how to find the test binary.
- **Edit to test binary** is the wall time of `cargo test --no-run` after a one-line edit in `src`, with the rest of the build warm.
- **Tests** is the count that libtest's summary line reports, passed and ignored.

| Release | Test run | Edit to test binary | Tests |
| --- | --- | --- | --- |
| 0.6.1 | 22 s (107 s user, 27 s sys) | 2 to 3 s | 1,809 passed, 2 ignored |

The 0.6.1 row was measured at commit 5c1f738, seven commits after the tag `v0.6.1`.

## Size

Each cell holds an archive's download size and its installed size. The download is the size of the archive that the release serves. The installed size is `du -sk` of what the archive unpacks to.

| Release | `ruta-macos.tar.gz` | `ruta-linux-x86_64.tar.gz` | `ruta-linux-aarch64.tar.gz` | `ruta-windows-x86_64.zip` |
| --- | --- | --- | --- | --- |
| 0.6.1 | not measured yet | not measured yet | not measured yet | not measured yet |

The competitors' official archives for macOS, measured with `du -sk` after unpacking. These are their latest releases on 2026-12-10, and every app is universal (x86_64 and arm64).

| App | Version | Download | Installed .app |
| --- | --- | --- | --- |
| Alacritty | 0.17.0 | 6.1 MB dmg | 14 MB |
| Ghostty | 1.4.0 | 34.1 MB dmg | 67 MB |
| iTerm2 | 3.7.9 | 78.1 MB zip | 275 MB |
| Kitty | 0.51.1 | 80.9 MB dmg | 247 MB |
| WezTerm | 20240203-110809-5046fc22 | 103.0 MB zip | 254 MB |
| Warp | 0.2026.12.02.08.21.stable_02 | 343.4 MB dmg | 882 MB |

## Speed

These numbers come from a release build.

1. **Launch** is the time from a cold launch to the first frame.
2. **Latency** is the time from a key press to its pixel. It needs a camera or a tool such as Typometer, so it is measured by hand.
3. **Throughput** is the time to `cat` a 100 MB file of text in one terminal.
4. **Idle CPU** is the CPU of the app and its shell host together with 8 terminals open at their prompts, as a percent of one core averaged over 60 s.
5. **Memory per terminal** is the resident memory of the app and the shell host with 8 terminals, minus that with 1, divided by 7.
6. **Frame time** is the time of a frame while an edge is dragged across the grid with 8 terminals.

| Release | Launch | Latency | Throughput | Idle CPU | Memory per terminal | Frame time |
| --- | --- | --- | --- | --- | --- | --- |
| 0.6.1 | not measured yet | not measured yet | not measured yet | not measured yet | not measured yet | not measured yet |
