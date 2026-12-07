# The shell host keeps a parsed terminal

The shell host of ADR 0008 kept the last 4 MiB of each shell's raw output, and a window that connected replayed those bytes into a new terminal. Anything older than 4 MiB was lost, which is about an hour of Claude Code's output. A replay that started in the middle of Claude Code's output showed scattered cells and no input box until Claude Code drew its whole screen again, which the window forced with SIGWINCH on macOS and Linux and couldn't force on Windows. A trim could also cut the data of an image in two, and a restart after a reboot needs a compact state to write to disk. Jan decided on 2026-12-07 that the shell host keeps a parsed terminal of each shell. This replaces the part of ADR 0008 that keeps the shell host unaware of terminal state. `.scratch/shell-host-term/` in the checkout has the tickets.

The shell host feeds every byte of a shell's output into an alacritty `Term` of the shell's size, with the scrollback of the window's terminal, and resizes it when the window resizes the shell. Its `Term` writes no answer to a terminal query, so a query gets one answer from the window's terminal while a window is connected and none while no window is. The shell host ends a synchronized update that times out, as alacritty's `EventLoop` does, and records a bell in output that no window received.

A window that connects gets escape sequences that rebuild the screen, the scrollback and the modes in a new terminal, as tmux does on attach: the lines of the scrollback and the screen with their colors and styles, the alternate screen, the cursor with its position, style and shape, the saved cursor, bracketed paste, the mouse modes, focus reports, the Kitty keyboard flags of the normal screen and of the alternate screen, the title and the colors that programs set. They go in the protocol's replay message, and a state longer than a frame goes on in output messages after it. The window parses them as it parses output, so a change to the terminal code changes no message. That answers the reason ADR 0008 gave against a terminal state in the shell host.

## Considered options

- **The raw 4 MiB of ADR 0008.** It loses the older output and shows a screen in pieces until the program draws again, which Windows can't ask for.
- **A larger raw buffer.** It moves the limit without removing it, makes each connect replay more, and still starts the replay in the middle of a screen.
- **A raw buffer on disk.** It keeps everything, but a connect replays all of it, and the file grows without bound while an agent works.

## Consequences

- Each shell's scrollback is held twice, in the shell host and in the window. Ten shells of 120 columns with full scrollback take about 330 MiB in the shell host (`docs/facts.md`, alacritty_terminal).
- The window no longer sends SIGWINCH after a connect, so a running program keeps its screen as it was. Windows behaves as macOS and Linux do.
- The state leaves out what alacritty's `Term` keeps private: the scrolling region, the tab stops, the character sets, the title stack and the older entries of the Kitty keyboard stacks. alacritty keeps one stack for each screen, and the state pushes the flags in force on each screen, so a pop leaves the window's terminal with no flags where the shell host's would go back to older ones. A program that set a scrolling region gets the whole screen back until it sets the region again.
- A connect while the shell host's parser is in the middle of an escape sequence or a character sends the window the rest of it as live output, which the window's new terminal shows as text. That needs a read of the PTY to end within a sequence and a connect to come before the next read.
- The protocol's version rose to 2, so the first update from 0.5.x asks "Restarting ends N terminals."
- The restart after a reboot (`.scratch/restart`) and images (`.scratch/terminal-features`) build on the parsed terminal.
