# Rust standards

These are the rules for every line of Rust in Ruta. They follow from "simplicity comes first" in `docs/design.md`. When a rule here and a design decision disagree, the design wins and this document changes. `GLOSSARY.md` names the things, and the code uses those names.

A rule is checked by a tool when a tool can check it, and in review otherwise. Jan settled these standards on 2026-12-01.

## The gate

A change is done when all three commands pass with no output beyond their success lines:

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The workflow `.github/workflows/check.yml` runs the gate on macOS, Linux on x86_64 and aarch64, and Windows for each push to `main` and each pull request. For a release, `release.yml` runs it for the tag, and the push to `main` skips it (`docs/releasing.md`). On Windows the screenshot tests and most window tests are `cfg(unix)`, so the gate there runs the core tests, the tests that need no POSIX shell, and the window tests of `src/windows/tests.rs`, which type `cmd.exe` commands there, and PowerShell commands in `src/windows/tests/shell_integration.rs`. When clippy or a test fails there, `.github/annotate.sh` turns the failure into annotations, which the public API serves at `api.github.com/repos/janlonden/ruta/check-runs/<job id>/annotations` without a login. The job's log needs one.

`./check.sh` runs the same on the Mac: the gate, the gate in the Linux container of `linux/README.md`, and clippy for the Windows target. Run it before a push to `main`. The Windows tests run only in CI. Each `cargo test` in it stops after 15 minutes, so a test that hangs fails the gate. Only one Linux part runs at a time on the machine, and a second one waits for it.

`install-test.sh` runs `install.sh` with fake `uname` and `curl` and checks which archive it asks for on each machine. With a fake `curl` that serves small archives, it checks that a Mac run installs `Ruta.app` and a Linux run installs the binary and the desktop entry. It runs a copy of `install.sh` whose `/Applications` is a folder of the test, so it never writes to the real one. The macOS and Linux jobs of `check.yml` run it, and so does the `mac` part of `./check.sh`.

`rustfmt.toml` sets only `edition = "2024"`. Formatting has no other options, so no one argues about it.

The hook `.githooks/pre-commit` runs rustfmt on the staged Rust files of every commit on every branch and puts the formatted code in the commit. Git runs no pre-commit hook for a merge without conflicts, a rebase or `git commit --no-verify`, so `cargo fmt --check` stays in the gate. Git does not turn on a hook from a clone by itself. Turn it on once per clone with `git config core.hooksPath .githooks`.

`Cargo.toml` has a `[lints]` table that sets `clippy::all` and `clippy::pedantic` to warn. It allows these pedantic lints, because the work of the app makes them noise:

| Lint | Why it is allowed |
| --- | --- |
| `cast_possible_truncation`, `cast_sign_loss`, `cast_precision_loss`, `cast_possible_wrap` | Pixel, cell, row and byte math moves between `f32`, `u16`, `u32` and `usize` all the time. A cast that is wrong shows up in a test. |
| `module_name_repetitions` | `grid::Grid` and `sidebar::Sidebar` are the glossary's names. |
| `too_many_lines` | A `match` over every command is long and flat, and splitting it adds names for nothing. |
| `must_use_candidate` | It asks for the attribute on every getter. The rule below puts `#[must_use]` where it matters. |

It also sets `wildcard_enum_match_arm` of the restriction group to warn, which checks that a `match` on one of our own enums lists every variant. A `match` on another crate's enum, such as GPUI's, alacritty's or the markdown crate's, allows that lint on the statement or the function that holds it. Clippy ignores an `allow` on a single arm.

A new `allow` needs a reason in the table above. An `allow` on a single item needs a comment that gives the reason.

## Functional core, imperative shell

The code has three layers. Each file belongs to one.

1. **Pure core.** No GPUI types and no I/O. A function takes values and returns a value. `arrangement`, `character_cells`, `claude_session`, `claude_settings`, `closed_terminals`, `colors`, `command`, `confirmation`, `cursor`, `editor`, `ending`, `font_size`, `grid`, `images` except its `file.rs`, `joining_characters`, `keyboard`, `keys`, `links`, `list`, `markdown`, `menu`, `mouse`, `notification_sequence`, `osc`, `output_reader`, `over_grid`, `palette`, `percent_decoding`, `pointer`, `position`, `search`, `search_in_files`, `settings_sheet`, `shell_integration`, `shell_program`, `shell_quoting`, `sidebar`, `sidebar_width`, `status`, `status_poll`, `terminal_size`, `theme_picker`, `themes`, `toolbar`, `update` and `welcome` are here. So are the parsing parts of `config`, `git` and `saved`, the lines of the frame log in `bench/line.rs`, the change of the config file's text in `config/edit.rs`, the protocol with the start of a new shell in `protocol/shell_start.rs`, the parsed terminal, the terminal state builder, the socket's path and the terminal file of `shell_host`, the ranking part of `file_search`, the query and the rows of `search_in_files`, the building of `file_tree`, the deciding parts of `claude_notifications` and `preview`, the rules of the theme on trial in `theme_trial/rules.rs`, the processes of a snapshot of the system's processes in `process/snapshot.rs`, and the rules of the process probe over what the system tells of processes in `process_probe/unix.rs` and `process_probe/windows.rs`. The module doc of `src/lib.rs` lists the files of each layer.
2. **Edge.** I/O without GPUI: the PTY and the child process, the process probe, the shell host and the window's connection to it, the `git` binary, the file system, the config file and the state file. A function in this layer does the I/O and hands plain data to the core. It does not decide anything the core could decide.
3. **Shell.** GPUI entities, views, windows and actions. The shell reads GPUI state, calls the core, and writes the result back. It is the only layer that holds state that changes over time.

The rules for the pure core:

- Data is a struct or an enum that derives `Clone`, `Debug` and `PartialEq`. A method that "changes" it takes `&self` or `self` and returns the new value. Example: `grid.resize(edge)` returns a `Grid`, and the caller replaces its old one.
- A function has no `&mut self`, no `&mut` argument and no out-parameter. A `let mut` is fine inside a function when no caller can see it.
- A function that returns the changed value carries `#[must_use]`, so a discarded result is a compile warning.
- A function is total where it can be. A state that must not exist has no representation: an enum for a choice, an `Option` for absence, a struct for values that belong together. Do not pass two `bool` arguments where one enum names the cases.
- A decision lives in the core. A view does not contain an `if` that the core could answer and a test could check without a window.

The rules for the shell:

- One event handler reads, calls the core, and writes once. It does not interleave decisions with mutation.
- `&mut self` on an entity is for the entity's own fields and for `cx`. A handler that needs a decision calls a core function.
- A shell type holds the smallest state it needs. A value that can be computed from other fields is computed, not stored.

## Iterators and control flow

- Use iterator chains (`map`, `filter`, `fold`, `flat_map`, `zip`, `any`, `all`, `find_map`, `collect`) for transforming data. Do not write an index loop with `i` when an iterator expresses it.
- A `for` loop is for side effects: sending a message, painting a cell, pushing into a GPUI list. It does not build a value by mutating an outer variable. Use `collect` or `fold` for that.
- Use `Option` and `Result` combinators (`map`, `and_then`, `ok_or`, `unwrap_or_else`, `is_some_and`) and `?` over nested `match`. Use `let ... else` for an early return. Use `match` when the cases are the point.
- A `match` on one of our own enums lists every variant. A `_` arm hides the next variant that someone adds. Clippy's `wildcard_enum_match_arm` checks it.
- Prefer early returns to deep nesting. Three levels of indentation in one function means it is two functions.

## Errors

- A function that can fail returns `Result`. No function in the app panics on input from the user, the file system, the config file, git or a child process.
- `unwrap()` and `expect()` appear only in tests, or on an invariant that the line above proves. The second case carries `expect("<the invariant>")`.
- The edge layer returns `anyhow::Result` with `.context("...")` that says what the app was doing. The core returns a small enum when a caller branches on the kind, and `Option` when failure has one cause.
- A failure the user must know about is shown in the app. A failure that doesn't matter is dropped with a comment that says why it doesn't matter. Nothing is dropped silently.
- Every public function that returns `Result` has an `# Errors` section in its doc comment.

## Ownership and speed

The code is fast by construction. `bench.sh` measures the speed numbers of `docs/performance.md`, and no test checks them. These rules are checked in review:

- A function takes `&str`, `&[T]` and `&Path`, and not `String`, `Vec<T>` or `PathBuf`, unless it keeps the value.
- No `clone()` of a collection or a `String` where a borrow works. A clone of an `Rc`, an `Arc`, a GPUI handle or a `Copy` type is fine.
- Code that runs per frame, per event or per file does not allocate when a buffer can be reused, and does not call `format!` or `to_string()`.
- A collection made from a known size uses `Vec::with_capacity`, and a chain calls `collect` once, at the end.
- Work that can block (disk, git, the walk of a file tree) runs on the background executor and never on the main thread.
- Work that repeats on the same input (shaped text, a ranked list of files) is done once and kept until the input changes.
- A function on a hot path may take `&mut` or a borrowed slice and mutate locally, against the rules of the pure core. It carries a comment that says why the path is hot. Hot paths today are the terminal's paint, the ranking of the file search, the rows of the sidebar, a step of a resize, the output reader's pass over a shell's output with the scan for the folders and the OSC 133 marks that shell integration reports and for notification sequences, the shell host's parsed terminal of a shell and the images of a terminal, because every byte the shell prints passes through the last three.

## Naming

- Follow the Rust API guidelines. A type is `UpperCamelCase`, a function and a module `snake_case`, a constant `SCREAMING_SNAKE_CASE`.
- Conversions are named by cost: `as_` borrows, `to_` allocates, `into_` consumes. A question is `is_` or `has_`. A getter has no `get_` prefix.
- A domain thing has the name in `GLOSSARY.md` in the code, in comments and in commit messages: `Terminal`, `Grid`, `Cell`, `Arrangement`, `Toolbar`, `Sidebar`, `Preview`. The glossary's "Avoid" words (`pane`, `tile`, `tab`, `layout` for the arrangement) do not appear.
- One name for one thing. If `focused` is the word in one module, it is not `active` or `current` in the next.
- A name says what the thing is or does. No abbreviations beyond `cx`, `len`, `pid` (the operating system's name for a process id), and `i` in a short closure. Write `index`, not `idx`.

## Modules and files

- A module `foo` is `foo.rs`, and its children are in `foo/`. There is no `mod.rs`.
- Tests of `foo.rs` are in `foo/tests.rs`, declared with `#[cfg(test)] mod tests;`. When that file grows past one screenful of topics, it declares children from `foo/tests/<topic>.rs`.
- Each module starts with a `//!` comment of one to three sentences: what it holds and which layer it is in.
- Imports are in the order that rustfmt gives (`std`, other crates, `crate`). No wildcard imports, except `use super::*;` at the top of a test module.
- An item is private unless another module uses it. Use `pub(crate)` for an item that only this crate uses, and `pub` only for what `main.rs` or an integration test needs.
- A file that mixes layers is split along the layers. A file over about 500 lines is read again for a second job.

## Don't repeat yourself

- A second copy of logic is extracted when both copies must change together. Two pieces of code that look alike but change for different reasons stay apart.
- One place knows each fact: a default key, a label, a size, a color, a path. Everything else reads it.
- Helpers live next to the code they help, in the lowest module that uses them. A helper that two modules need moves to the lowest module that both can reach.
- Tests share builders and assertions in one helper module per area. A test body shows what is special about the case and nothing else.
- A macro is the last tool. A function, a closure or a generic comes first.

## Styling uses named values

- Every length, color, radius, shadow, duration and font weight that draws something is a named constant in `look.rs`, or a field of `Theme` for a color. The views and `terminal_view/paint.rs` hold no `px(<number>)`, no color literal and no `FontWeight::` variant.
- A name says its role, such as the gap between rows or the corner of a box over the grid, and not its value.
- A length that grows with the font size goes through `look::scaled`. Gaps, corners and padding keep their pixel sizes, as "Look" in `docs/design.md` says.
- The config file keeps its current styling keys and gains none for this.
- A new value that is close to an existing one reuses the existing one. When the two cannot be one, ask Jan, because merging changes how the app looks.
- A value that must equal another, so that an edge or a gap lines up with its neighbour, is defined from that value in `look.rs`, as `SIDEBAR_INSET` is from `GAP`. A window test checks that the two edges or gaps match on the screen.
- Two values that are equal by chance keep their own names when their roles differ, so a change to one role leaves the other. Two names become one only when they name one role, and only with Jan's pick.

## Comments and docs

- A comment says why. It does not repeat the code or describe the change. The commit message does that.
- Every public item has a `///` comment of one sentence or more. A private item has one when its purpose is not clear from its name and type.
- A comment names the domain term and the design section it comes from when a rule is not obvious, for example "`docs/design.md`, Grid and terminals".
- No doc or comment compares Ruta with another app: no sizes or speeds of other terminals, and no "as in Ghostty". Names of libraries, protocols and programs that run in Ruta are fine.
- Prose in comments, docs and commits follows the writing rules in Jan's global `CLAUDE.md`.

## Tests

- A pure core function has plain unit tests with no GPUI. A property of the core that must hold for all inputs (rectangles never overlap) has a test that checks many inputs.
- A test makes its scratch folders with `testing::folder`, which deletes them when the test ends. A folder that the tests of a run share, such as the folders of one shell host, comes from `testing::shared_folder` and goes when the run ends.
- A test of many generated cases takes its count from `testing::cases`, which gives a small count by default and the full count when `RUTA_TEST_CASES=all` is set, as CI sets it.
- Where the code takes a wait's length as a parameter, a test passes a short length, such as 100 ms, and doesn't wait out the app's length. One test reads the app's length from where the app's code keeps it, without waiting for it.
- A behavior of the app has a window test with simulated events. A window test drives the app the way a user does: a key, a click, a drag.
- A window draws again after each typed key, so a test types a line as one input event with `testing::type_line_at_once`, as an input method commits text. A test of what typed keys do types key by key with `type_line` or `simulate_input`: the keys of a terminal, the fields, find, the palette and the sidebar's letter jump.
- A test name is a sentence about behavior, such as `a_resize_moves_every_terminal_that_shares_the_edge`. It does not name the function.
- A refactor keeps every test and its meaning. A test is rewritten only to remove repetition or to follow a rename, and it never gets weaker.
- The one exception is a test that is deleted. A test may be deleted only when one of these rules holds, and the body of the commit that deletes it names the rule:
  1. It asserts a value that the code restates, such as a constant or a table copied from the source.
  2. Every way it can fail would also fail another test that stays.
  3. It tests a library, such as GPUI, alacritty_terminal or toml, and not Ruta's behavior.
- A bug fix starts with a test that fails.
- `RUSTC_BOOTSTRAP=1 <test binary> -Z unstable-options --report-time` prints the time of each test, which finds the slowest ones. Stable Rust rejects the flag without the variable. `cargo test --no-run --message-format=json` names the test binary in the `executable` field of the message whose target kind is `lib`. The test binary of the `bin` target holds no tests.

## Dependencies and `unsafe`

- Adding a crate needs a reason in a comment above it in `Cargo.toml`, as the existing ones have. Prefer the standard library when it does the job in a few lines.
- `unsafe` appears only at the operating system's edge (`pty.rs` and its children, `process.rs`, the named pipe of the shell host in `shell_host/pipe.rs`, the private folders of `shell_host/files.rs`, the signals and the hidden window of `shell_host/session_end.rs`, the local time of `local_time.rs` and, in the tests, the deletion of the folder of the run at exit in `testing.rs`), wrapped in a small safe function. Every `unsafe` block has a `// SAFETY:` comment that states why it is sound.
