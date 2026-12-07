# A shell host keeps the shells running after Ruta quits

`docs/adr/0009-the-shell-host-keeps-a-parsed-terminal.md` replaces the part of this decision that keeps the shell host unaware of terminal state. The shell host keeps a parsed terminal of each shell in place of the last 4 MiB of raw output, and a window that connects gets the terminal's state in place of a replay.

A quit, a restart after an update or a crash of the window ends every shell today, and with them every coding agent that runs in Ruta. People who keep long agent sessions in tmux or Zellij won't give that up. Jan decided on 2026-12-04 that a separate process, the shell host, owns the shells, so that they survive a quit, a restart after an update and a crash of the window. They don't survive a logout or a reboot. This replaces "A daemon that keeps processes alive after quitting" in the list of what version 1 left out. `docs/design.md` and `GLOSSARY.md` change when the shell host ships. `.scratch/shell-host/` in the checkout has the tickets.

The shell host is the `ruta` program started with a flag. It owns the PTY of each shell and keeps the last 4 MiB of each shell's raw output, trimmed at a line break, or before an ESC that isn't followed by `\` when the kept part holds no line break, because Claude Code's default renderer writes no line feed. It knows no grid, no arrangement and no terminal state. A window that connects replays a shell's buffered output into a new terminal, drops the replies to the terminal queries in the replayed bytes, and then follows the live output. The window saves the arrangement after each change, so a crash loses none of it. Each program path has its own shell host, so a build in `target/release` and the installed Ruta don't share shells. A launch starts the shell host when none runs, and the shell host exits when its last shell ends and no window is connected.

A quit and closing the last window keep the terminals. Closing one of several windows ends its terminals. "End all terminals and quit" ends every shell.

## Considered options

- **The shell host holds the full terminal state** and sends a window a snapshot of the screen and scrollback, as tmux does. The snapshot is exact, but every change to the terminal code is then a change to the shell host. An update that changes the shell host ends the shells, so the shell host has to change as rarely as possible.
- **A launch brings back the scrollback and starts new shells.** The agents still end, so the people who use tmux for this would still stay with tmux.
- **Quit ends the terminals, and a second command keeps them.** The users this is for would have to remember that command at every quit.
- **One shell host per user.** A `cargo run` build started from a session would connect to the shells of the Ruta that runs that session.
- **macOS and Linux first.** Windows would behave differently for at least one release, and every doc and test would need a platform exception.

## Consequences

- The shell host and the window share a protocol version. Before "Restart Ruta", the window asks the newly installed program for its version. Only a different version asks "Restarting ends N terminals.", and that release's notes say why.
- A bell in output that no window has received sets the attention mark at the next connect. No notification is posted while Ruta is closed.
- The quit confirmation goes away, because a quit ends nothing. The question moves to "End all terminals and quit".
- Idle shells stay in the shell host until the user ends them.
- On Windows the old shell host keeps running from `ruta.exe.old` after an update, so Ruta can delete that file only once the old shell host has exited. Each start tries again.
- The socket on macOS and Linux and the named pipe on Windows must be open only to the current user, because a connection can type into every shell.
