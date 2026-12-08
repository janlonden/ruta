# A Notification hook in Claude Code's settings instead of the bell

Claude Code sends nothing to a terminal it doesn't recognise, and its default channel `auto` doesn't recognise Ruta (`docs/facts.md`, "Claude Code in Ruta and in tests"). Ruta 0.5.0 offered to set `"preferredNotifChannel": "terminal_bell"` in Claude Code's settings, so that Claude Code rang the bell when it waited for the user. Jan decided on 2026-12-07 that Ruta offers a Notification hook in Claude Code's settings instead. The hook prints a `terminalSequence` with OSC 777, Claude Code's title and its message, only when `RUTA` is set, which Ruta sets in every shell it starts. Outside Ruta it prints nothing. `.scratch/notifications/` in the checkout has the spec and the tickets.

## Trade-offs

- **A hook that acts only inside Ruta, against a key that acts in every terminal.** `terminal_bell` is one key that Claude Code reads, but it makes Claude Code ring the bell in every terminal. A user of iTerm2 or Ghostty then loses the notifications that `auto` gave them there. The hook is a shell command in the user's settings, which is more for Ruta to write and for the user to read, and it depends on `sh` and `sed` on macOS and Linux and on PowerShell on Windows. It runs on every notification in every terminal, and outside Ruta it exits at once.
- **Ruta's own name, against a name Claude Code knows.** Ruta could answer XTVERSION as `kitty`, `ghostty` or `iterm2`, and `auto` would then pick that terminal's channel with no change to the user's settings. Programs would then expect the features of that terminal from Ruta, and Ruta doesn't have them. Ruta sets `TERM_PROGRAM=ruta` and gives XTVERSION no reply.
- **The notification's own text, against a bell.** OSC 777 carries Claude Code's title and message, so the notification says what Claude Code waits for. A bell's notification shows only the terminal's title and folder.

## Considered options

- **(a) Keep the offer of `terminal_bell`.** A bell in every terminal, and the user's other terminals lose their own notifications.
- **(b) Answer XTVERSION with another terminal's name.** No write to the user's settings, but Ruta claims features it lacks.
- **(c) A Notification hook that tests `RUTA`.** The choice.

## Consequences

- Ruta no longer writes `terminal_bell`. A user who set it keeps the bell, gets no offer of the hook, and Ruta leaves their file alone. Ruta offers the hook only while the key is missing or `auto`, because every other channel already reaches Ruta or is the user's choice.
- Ruta knows its hook by its command. A later Ruta that changes the command doesn't know the old hook, and would offer to add the new one beside it.
- The state file keeps the answer "Not now" under the key `claude_bell_declined`, so a "Not now" to the bell offer keeps the new offer hidden.
- The hook stays in Claude Code's settings when Ruta is removed. `docs/install.md` says how to remove it.
- Claude Code writes a hook's `terminalSequence` only in an interactive session with its interface open, and it checks the sequence first (`docs/facts.md`, "Claude Code in Ruta and in tests").
