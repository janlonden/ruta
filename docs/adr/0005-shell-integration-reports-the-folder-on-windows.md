# Shell integration reports the folder on Windows

On 2026-12-08 the PowerShell script gained the exit status, which replaces the consequence that the integration reports only the folder. Each prompt now prints `OSC 133 ; D ; <code>` with the exit code of the last command and `OSC 133 ; A` before the folder. Where PSReadLine reads the command line, the script also wraps `PSConsoleHostReadLine`, which prints `OSC 133 ; C` after each line that isn't blank. A terminal on Windows still counts as running while its shell has a child process. cmd still reports only the folder. `docs/design.md` ("Terminal features") has the details.

On 2026-12-11 the startup files of zsh, bash and fish (ADR 0013) gained the folder in `OSC 7` at each prompt, which replaces the consequence that macOS and Linux keep asking the OS for the folder while a shell waits at its prompt. The shell host now finds the reports on every platform, and on macOS and Linux it resolves their links. While the focused terminal's shell waits at its prompt in the folder it reported last, the window doesn't ask the OS for the folder between two rounds of the status poll, and the sidebar follows each report at once. A running command, a `C` mark since the last round, or a shell that reported no folder brings the asking back, because a command can change its folder without a report. The status poll still asks the OS every half second, so a shell whose folder differs from its report (one that `exec` replaced, or a report of a remote shell over ssh) gets the asking back at its next round. The idle CPU of 8 terminals (`docs/performance.md`, number 4) was the reason. `docs/design.md` ("Sidebar") has the details.

On Windows, the sidebar learns a terminal's folder from shell integration. Ruta wraps the prompt function of pwsh and powershell and sets cmd's `PROMPT` variable, so that each prompt prints its folder in an escape sequence (OSC 7 or OSC 9;9). Ruta parses the sequence itself, because vte 0.15 handles neither. Jan decided this on 2026-12-02.

Windows has no `/proc/<pid>/cwd` and no `proc_pidinfo`. The process's working folder exists, but PowerShell's `cd` (`Set-Location`) doesn't change it. Asking the OS would give the folder where pwsh started, for the shell that Ruta starts by default.

## Considered options

- **A line in the user's PowerShell profile**, as Windows Terminal documents. It works, but the sidebar is wrong until each user finds and adds the line.
- **Reading the folder from the process's memory** (`NtQueryInformationProcess` and `ReadProcessMemory`). It needs unsafe calls into undocumented structures and is still wrong for PowerShell.
- **OSC 133 marks for running and idle.** They need a PSReadLine hook as well as the prompt function. Ruta instead counts a terminal as running while its shell has a child process, which also works for shells without integration.

## Consequences

- Ruta starts pwsh with `-NoExit -Command` and a script that wraps the prompt function after the profile has run. A prompt tool that replaces the prompt function later loses the report.
- Other shells (Git Bash, nu and the rest) get no integration. The sidebar follows their folder only if the user's own prompt prints OSC 7 or OSC 9;9.
- macOS and Linux keep asking the OS for the folder, so nothing changes for zsh, bash or fish.
- Telling a failed command from a clean exit still waits for a later version. The integration reports only the folder.
- `Start-Process` and `Start-Job` leave a child of pwsh behind, so Ruta counts the terminal as running and asks before closing it.
