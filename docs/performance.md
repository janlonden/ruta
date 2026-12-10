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
| 0.7.0 | 15 s (54 s user, 32 s sys) | 2.3 s | 19 s | 31 s | 1,781 passed, 2 ignored |

The 0.6.1 row was measured at commit 5c1f738, seven commits after the tag `v0.6.1`. The 0.7.0 test numbers were measured on the branch `fast-tests-review` at 9880ced before the release, while Finder used one core of the Mac the whole time. Commit 04c754b, before 8b272f4 shortened the two tests of a long command, ran in 12.7 to 13.6 s on a quieter machine earlier that day. The full check of 0.7.0 is the second of two runs, with nothing to build. The fast-tests track set two goals for 0.7.0 and missed both: a test run under 5 s (measured 15 s) and an edit to a passing result under 8 s (measured 19 s).

## Size

Each cell holds an archive's download size and its installed size. The download is the size of the archive that the release serves, from `ls -l`. The installed size is `du -sk` of what the archive unpacks to. A MB is 1,024 KB of 1,024 bytes, the unit of `du -sk`, so a download of 6,818,160 bytes is 6.5 MB.

| Release | `ruta-macos.tar.gz` | `ruta-macos-arm64.tar.xz` | `ruta-macos-x86_64.tar.xz` | `ruta-linux-x86_64.tar.gz` | `ruta-linux-aarch64.tar.gz` | `ruta-windows-x86_64.zip` |
| --- | --- | --- | --- | --- | --- | --- |
| 0.6.1 | 22.2 MB, 57 MB | not in the release | not in the release | 18.9 MB, installed not measured yet | 18.6 MB, installed not measured yet | 11.6 MB, installed not measured yet |
| 0.7.0 | not in the release | 6.5 MB, 21.8 MB | 7.6 MB, 23.4 MB | not measured yet | 16.5 MB, 37.4 MB | not measured yet |

0.6.1 shipped one universal macOS app, and 0.7.0 ships one app for Apple Silicon and one for Intel (`docs/adr/0014-one-macos-archive-for-each-kind-of-mac.md`). The 0.7.0 numbers come from release builds of the branch `size` at e181edd, before the release, packed by the steps of `.github/workflows/release.yml` run by hand. The Linux aarch64 binary was built in the Linux container, and its installed size is `du -sk` on the Mac's APFS, which has 4 KB blocks as ext4 has. The Linux x86_64 and Windows releases can't be built on the Mac, so their cells wait for the release. The log of each release build prints its archive's size and the installed size, measured as in this table, except that on Windows it prints the bytes of `ruta.exe`. The goals for 0.7.0 are an Apple Silicon download of at most 8 MB, which 6.5 MB meets, and an installed Apple Silicon app of at most 20 MB, which 21.8 MB misses. The release's budget for that app is 22 MB, because the cuts that would bring it under 20 MB each need a feature that GPUI doesn't have yet.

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
