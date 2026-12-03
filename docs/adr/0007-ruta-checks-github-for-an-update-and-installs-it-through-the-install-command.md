# Ruta checks GitHub for an update and installs it through the install command

An installed Ruta asks GitHub for the latest release at launch and once a day after that. When the release is newer than the running version, a mark in the toolbar offers to install it. A click opens a new terminal on the grid that runs the platform's install command from the README, the same command as a first install. Ruta doesn't restart on its own. Once the file of its program has changed, the mark offers "Restart Ruta". Jan decided this on 2026-12-03. It replaces the consequence of ADR 0004 that Ruta has no auto-update.

This is the first network request Ruta makes. Ruta runs `curl` as a child process to make it, so the app keeps GPUI's `NullHttpClient` and adds no HTTP crate. The config key `check-for-updates = false` turns the check off, and Ruta then makes no request at all. A failed check shows nothing, and Ruta tries again at the next check.

A build from source, such as `target/release/Ruta.app` or `cargo run`, makes no check. An install from it would replace the installed copy, which is a different program from the one running.

## Considered options

- **An updater in Rust** that downloads the archive, checks its checksum and swaps the files. It repeats what `install.sh` and `install.ps1` do, needs an HTTP client and archive code in the app, and adds a second install path to test.
- **The install script run in the background**, with only success or failure shown. A terminal can't tell a failed command from a clean exit without shell integration, so Ruta couldn't report the result, and the user would see no output.
- **A check only on request** ("Check for updates"). The user would learn about a release only by asking.
- **A restart right after the install.** Quitting ends every shell and its processes, so the user picks the moment.

## Consequences

- On Windows, `install.ps1` renames the running `ruta.exe` to `ruta.exe.old` before it puts the new one in place, because Windows allows renaming a running exe but not overwriting it. The next launch deletes `ruta.exe.old`. Running the install command by hand while Ruta runs works too.
- Ruta knows that an install went through when the file of its program differs from the one it started from. All three install scripts put a new file at that path.
- The GitHub API allows 60 unauthenticated requests an hour from one address. One check per launch and per day stays far below that.
- The first full test of the feature is the release after the one that adds it.
