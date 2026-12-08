# Terminal text is saved for a restart

The shell host keeps the shells through a quit, but a logout or a reboot ends them (ADR 0008). A launch after that restored the arrangement with new shells and empty terminals, so a day's context was gone at every reboot. No process survives a reboot, and on macOS and Windows none survives a logout. Jan decided on 2026-12-07 that Ruta saves the text of each terminal to disk, shows it again after a restart, and starts Claude Code's session again where one ran. `.scratch/restart/` in the checkout has the spec and the tickets.

The shell host writes the scrollback and the screen of each parsed terminal (ADR 0009) to a file in the folder `terminals`, in the folder of the saved windows. It writes a terminal 5 seconds after its output stops, and every terminal at once at the signal of a logout or a shutdown. A shell that ends removes its file, and "End all terminals and quit" removes every file. A launch that finds a new shell host, or none, shows a terminal's saved text above its new shell. While Claude Code runs in a terminal, Ruta records its session id from `~/.claude/sessions/<pid>.json`, and after a restart it types `claude --resume <id>` into the new shell.

## Trade-offs

- **Terminal text on disk, against the secrets it can hold.** A program can print a token or a password, and the file keeps it until the shell ends. Only the current user can open the folder and its files: mode 0700 and 0600 on macOS and Linux, and an access list with only the user's account on Windows. iTerm2 and Ghostty keep their restored text the same way.
- **`claude --resume` from an undocumented file, against waiting for a documented way.** `~/.claude/sessions/<pid>.json` is not in Claude Code's docs and can change in any release. `claude agents --json` is documented, but nobody has confirmed that it lists plain interactive sessions. When the file is missing or has no session id, Ruta types nothing, so a change to the file loses the resume and not the text.

## Considered options

- **(a) The text alone.** A restart shows the old text and a new shell. It is part of (b), and without the resume the agent's session still has to be found by hand.
- **(b) The text and the resume of Claude Code.** The choice.
- **(c) Keep the shell host through a logout with systemd linger.** It covers only Linux and only a logout, and not a reboot.

## Consequences

- A file is written 5 seconds after its terminal's output stops, so a busy terminal that never pauses for 5 seconds isn't written until it does. A power loss loses what arrived since its last pause.
- The shell host listens for the end of a session: SIGTERM and SIGHUP on macOS and Linux, and `WM_QUERYENDSESSION` and `WM_ENDSESSION` to a hidden window on Windows (`docs/facts.md`, "The end of a session"). After the signal it removes no file, because the system ends the shells next.
- Every shell host of the user writes to one folder, one for each program path, so a file's name holds the shell host's number and the shell's.
- A shell killed after a logout's signal keeps its file, and so does a shell host killed without one. Files that no saved window shows are left to the launch to remove.
- The window sends the restored text to the new shell host with the open of the shell, so the text survives a later quit and the next restart. That changed the protocol's version.
- The window tells the shell host each terminal's Claude Code session in a message of its own, which changed the protocol's version again.
- A launch removes the files that the saved windows it read don't name, except those of the shell host it connected to. A development build and the installed Ruta share the folder and the saved windows, so a launch of one keeps the other's files while the saved windows name them.
