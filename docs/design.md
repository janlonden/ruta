# Ruta design

Ruta is a desktop app that arranges terminals on a grid and shows the files and git changes of the focused terminal's folder. This document holds the design that Jan settled on 2026-11-30. `GLOSSARY.md` defines the terms, and `docs/adr/` records the decisions that are hard to reverse.

Simplicity comes first in every part of the app. When a later choice is open, pick the option with fewer concepts.

The Rust code follows `docs/rust-standards.md`.

The layout was tried in a prototype before it was chosen, and Jan picked its variant A. The prototype uses Option keys and fake terminals, and its "distribute evenly" rearranges terminals. This document overrides it on those points.

The look was tried in a second prototype. Jan chose its variant C on 2026-12-01. Its confirmation is a row inside the terminal, and this document keeps the dialog instead, because quitting asks the same question and has no terminal to put a row in.

The key labels were tried in a third prototype. Jan chose its "two tone" style on 2026-12-01. The prototype draws it in the system font at 14 pixels, and the app draws it in its own font at the font size.

The look without hairlines was tried in a fourth prototype. Jan chose its variant AB on 2026-12-01: no hairlines, a background on every terminal, and faded text in the terminals without the focus. Jan dropped the faded text later the same day, so a terminal without the focus draws its text like the focused one.

The app icon was tried in a fifth prototype, over eight rounds. Jan chose T2 of round 7 on 2026-12-01, without color: a square on its corner, with a prompt sign and a dash inside it.

The preview was tried in a sixth prototype, over four rounds. Jan chose its variant C, the sheet, on 2026-12-02. The prototype is the branch `prototype/preview`, which never merges.

## Grid and terminals

- The grid has 24 columns and 12 rows by default. The config file sets both numbers, from 4 to 200 columns and from 2 to 200 rows.
- A terminal covers a rectangle of whole cells. Terminals never overlap.
- Terminals grow into empty cells. The smallest terminal that can grow takes one row or column of cells, and the search repeats until no terminal can grow. Two neighbours of a hole therefore share it.
- A hole stays open when four terminals surround it and none can grow into it as a rectangle. The next "new terminal" takes it, while "split side by side" and "split one above the other" always split the focused terminal.
- A terminal is at least 4 cells wide and 2 cells high. The app refuses a resize or a new terminal that would go below that.
- A new terminal splits the focused terminal in half. "New terminal" splits along the longer side, "split side by side" puts the halves next to each other, and "split one above the other" stacks them. The focused terminal keeps the left or top half, and the new terminal takes the right or bottom half and gets the focus. The new terminal runs the shell (see "Terminal features") in the focused terminal's folder, and so does the first terminal of a new window. A first launch with no saved arrangement opens one terminal in the home folder.
- A resize moves a shared edge by one cell. The edge extends over every terminal that must move with it for all of them to stay rectangles. A resize key moves the right edge for Left and Right, and the bottom edge for Up and Down, one cell in the arrow's direction. When that edge is the window edge, the left or top edge moves instead, still in the arrow's direction. Whether the terminal grows or shrinks depends on where it sits.
- Moving a terminal swaps it with its neighbour in that direction.
- Zooming draws the focused terminal over the whole grid. The other terminals keep their rectangles and keep running, and they aren't drawn, so their shells keep their sizes. The zoomed terminal's shell gets the size of the whole grid, and its own size back when the zoom ends. The same command ends the zoom, and so does any other change of the arrangement that the user makes: a focus move, a new terminal, a split, a close, a minimize, a restore, a swap, a resize and "distribute evenly". A focus key moves to a neighbour on the grid even while the zoom covers it, so `⌘⌥←` from a zoomed terminal with a left neighbour focuses that neighbour and ends the zoom. A new grid size from the config file keeps the zoom. When the shell of another terminal exits, the zoom stays, because the user didn't ask for that change. When the shell of the zoomed terminal exits, the zoom ends. While a terminal is zoomed, no edge shows and a drag on its title does nothing. The app doesn't save the zoom.
- "Distribute evenly" gives the terminals equal widths and heights while each one stays where it is. It runs only on request. When the number of terminals doesn't divide the number of columns or rows, some terminals are one cell larger (five terminals on 24 columns are 5, 5, 5, 5 and 4 wide).
- Closing a terminal asks for confirmation only when a command is running. A terminal closes when its shell exits.

## Terminal features

Version 1 has scrollback, search in the scrollback, selection with copy and paste, select all, true color, and reflow on resize. It leaves out ligatures and inline images.

When the button comes up after a selection with the mouse in a terminal, Ruta copies the selected text to the clipboard as plain text. That holds for a drag, a double click that selects a word, a triple click that selects a line, and a Shift-click that extends the selection. A plain click clears the selection and leaves the clipboard as it was, and so does a selection with no text in it. Select all doesn't copy, so `⌘A` and then `⌘C` on macOS, or `Ctrl+Shift+A` and then `Ctrl+Shift+C` on Linux and Windows, copy everything. The preview doesn't copy a selection when the button comes up.

A drag that selects in a terminal scrolls when the pointer goes past the edge of the text: above the top it scrolls back into the scrollback, and below the bottom it scrolls toward the newest line. The selection end follows to the line at that edge. The scroll goes on in steps of 50 milliseconds while the pointer rests past the edge, so the mouse doesn't have to move. Each step scrolls one line just past the edge, and one more line for each line height further out. It stops when the pointer comes back over the text or the button comes up. The wheel during such a drag scrolls and moves the selection end to the character cell under the pointer at once. Nothing scrolls on the alternate screen, which has no scrollback, or for a drag that a program in mouse mode gets as reports. Jan decided this on 2026-12-03. The preview keeps GPUI Kit's own selection.

"Clear scrollback" drops the scrollback and the lines above the cursor, so the prompt moves to the top. The terminal clears them itself, because a shell that clears the screen pushes the screen into the scrollback. Only the cursor's line stays, so a prompt of two lines loses its upper line until the shell draws the next prompt. On the alternate screen it changes nothing, because a program such as vim owns that screen.

The wheel and four keys scroll the scrollback: Shift+PageUp and Shift+PageDown by one page, and `⌘Home` and `⌘End` to the top and the bottom. PageUp and PageDown without Shift go to the program, as in other terminals. The alternate screen has no scrollback, so the four keys do nothing there. Typing scrolls back to the bottom.

A terminal runs the user's login shell with `TERM=xterm-256color` and `COLORTERM=truecolor`. An app started from the Dock gets only the system's folders on PATH, and Ruta's shells start from that PATH. When `~/.local/bin` exists and isn't on PATH, Ruta puts it first in its shells' PATH, as Herdr does. Claude Code, pipx and uv install their commands there, and the user's startup files may not add it. On macOS, `path_helper` in `/etc/zprofile` then moves it behind the system's folders, so a command of the same name in a system folder wins. On Linux it stays first. Ubuntu's `~/.profile` already puts it on the session's PATH, and then Ruta leaves PATH as it is. An entry written as `~/.local/bin` doesn't count as the folder, so Ruta adds the folder once more, which does no harm.

On Windows a terminal runs `pwsh.exe` with `-NoLogo` when PowerShell 7 is on PATH, and `powershell.exe` with `-NoLogo` otherwise. PowerShell reads its profile without a login flag. Ruta leaves PATH as it is there. PowerShell's `Set-Location` doesn't change the working directory of its process, so on Windows the shell tells Ruta its folder through shell integration (ADR 0005). Ruta picks the integration from the file name of the shell program, as it picks the quoting, so a `shell` key that names pwsh, powershell or cmd gets it too. Ruta starts `pwsh.exe` and `powershell.exe` with `-NoExit -Command` and a script after the shell's own arguments. The script runs after the profile and wraps the prompt function. If the shell's own arguments have `-Command` or `-File` (or `-c` or `-f`), which take the rest of the command line, Ruta adds none, and the shell reports its folder only if its own prompt prints OSC 7 or OSC 9;9. Each prompt then prints `ESC ] 9 ; 9 ; "<folder>" ESC \` before the user's prompt. A location that isn't a folder, such as `HKCU:\`, prints nothing. A prompt tool that replaces the prompt function after the profile has run loses the sequence. Ruta starts `cmd.exe` with `PROMPT` set to `$e]9;9;$P$e\` followed by the user's `PROMPT`, or `$P$G` when it is unset. Other shells, such as Git Bash and nu, get no integration, and their terminal's folder follows `cd` only if their own prompt prints OSC 7 or OSC 9;9. On Windows a terminal's folder is the folder its shell reported last, else the folder the shell started in. The sidebar, the toolbar, links, a new terminal, a split and the saved windows use that folder. macOS and Linux ask the system for the folder.

The `shell` key of the config file picks the shell on every platform. It is a program and its arguments, such as `shell = ["C:\\Program Files\\Git\\bin\\bash.exe", "-l"]`. Each new terminal reads it when its shell starts, so a change applies to the next new terminal and the running ones keep their shells. A list without a program is a problem of the config file, and so is a program that is neither a file nor in a folder on PATH. On macOS and Linux the file must have an execute bit. On Windows a program named without an ending is found by its `.exe`, as Windows starts it.

When a new terminal's shell can't start, for example because its program was removed after the config file was read, the terminal doesn't open. The problems box over the bottom of the grid (see "Look") names the program, the folder and the error, under the heading "A new terminal didn't open:". The config file's problems keep their own heading above it, which names the file and says that the last good settings stay. The line stays until a shell starts or the config file changes. On macOS and Linux a folder that is gone doesn't stop the shell, because alacritty_terminal ignores a folder it can't enter, and the shell starts in Ruta's own working folder. On Windows the shell doesn't start in a folder that is gone.

The file name of the shell program, in any case and without `.exe`, picks how a dropped path and "Open in editor" are quoted. `pwsh` and `powershell` get PowerShell's quoting, `cmd` gets cmd's, and every other shell gets the POSIX quoting of sh, bash, zsh and fish.

## Find in the scrollback

- `⌘F` on macOS and `Ctrl+Shift+F` on Linux and Windows open the search row at the bottom of the focused terminal, with the keyboard in its field. The row belongs to that one terminal, so it is not a box over the grid, and it stays open while another terminal has the keyboard. `Ctrl+F` on Linux and Windows goes to the program, as Ctrl and a letter do in other terminals. The key on an open row selects its query.
- The search covers the scrollback and the screen. On the alternate screen it covers the screen only, because that screen has no scrollback.
- The query is plain text, with no regex. It ignores case unless it has a capital letter.
- Each change to the query goes to the most recent match, the one nearest the bottom, highlights it and scrolls the terminal so the match shows. The current match has the yellow of the 16 colors behind it, and its text takes the terminal's background color.
- Every other match on the screen has a faint yellow behind it: the yellow mixed into its background at the share of the accent that selected text gets. Its text keeps its color. The selection wins over the faint yellow, and the current match wins over the selection.
- The row shows the current match's place and the number of matches, such as "3 of 17". The place counts from the newest match, so Enter raises it and Shift+Enter lowers it.
- Enter goes to the previous match, older and further up, and Shift+Enter to the next match, newer and further down. Neither moves past the oldest or the newest match.
- A query with no match says "No match" in the row and leaves the scroll where it was.
- Esc closes the row, clears the highlight, scrolls back to the bottom and gives the keyboard back to the terminal. The row's "close" label does the same.
- While the row is open, the window gives the keyboard back to its field, such as after the palette closes or a focus key returns to the terminal. A click in the terminal's text gives the text the keyboard and leaves the row open.
- The field edits as the rename field does (see "Keyboard"). Its Enter, Shift+Enter and Esc are GPUI Kit's keys, and the config file doesn't change them.
- Output that arrives while the row is open finds the query again, which updates the count and the highlights. The current match stays on the same text, and the terminal doesn't scroll to it. A newer match below it raises its place by one. "Clear scrollback" finds the query again too.
- The first output after a search finds the query again at once, and starts a pause of 200 milliseconds. Output during the pause is found when the pause ends, which starts the next pause, so a stream of output costs one search per pause. Until then the count and the highlights show the matches in the text before that output. The highlights move up with the text that output scrolls. Once the scrollback is full it gains no lines, and output that scrolls moves the text away from its highlights for up to one pause. A search of a full scrollback of 10,000 lines of 100 columns takes about 10 milliseconds in a release build and 60 in a debug build. It runs on the main thread, because it holds the terminal's lock, which the paint and the reader of the shell's output also take, so a search on another thread would hold up the paint as long.
- The search keeps the current match by its place counted from the oldest match. When the scrollback is full, new output drops its oldest lines, and each match that leaves with them moves the current match to the next newer one. A program that rewrites the screen above the current match and removes or adds a match there also moves the current match to another one.

## Titles and marks

- A terminal's title is, in order, its manual rename, the title its program set with OSC 0 or OSC 2, the command in the foreground, the command that ended while the terminal was minimized, and the shell's name. vim and ssh set a title this way.
- A program's title loses its control characters and stops at 200 characters, because any program can set one. An empty title or a reset brings back the command or the shell's name. The app doesn't save a program's title, only the rename.
- A window's title is the title of its focused terminal, so the Window menu, Mission Control and the task bars of Linux and Windows name the window by it. A window with no focused terminal is titled "Ruta".
- A terminal shows whether it is running or idle. Windows has no foreground process group, so there a terminal is running while its shell has a child process that hasn't exited. The newest child is the command in the foreground, and the title is its program's name without `.exe`, such as `PING`. `Start-Process` and `Start-Job` leave a child of pwsh behind, even when the program runs in its own window or in the background. A terminal on Windows that started one is running, and closing it or quitting asks first, where macOS and Linux wouldn't ask.
- A minimized terminal whose command ended gets an ended mark, which stays until the terminal is restored.
- A terminal whose program rings the bell gets an attention mark, unless it is the focused terminal of the active window. The mark stays until the terminal is the focused terminal of the active window, so a minimized terminal keeps it until it is restored. The app doesn't save the mark.
- A terminal shows one mark, the first of ended, attention, running and idle that applies. The mark is a dot. It is hollow when idle, filled with the accent when running, yellow for attention and red when ended. The yellow and the red are those of the 16 colors.
- A bell makes no sound and flashes nothing.
- Telling a failed command from a clean exit needs shell integration, and waits for a later version.

## Notifications

- A terminal that gets the attention mark while its window isn't the active window also posts an OS notification. That covers Ruta in the background and another Ruta window in front. Notification sequences (OSC 9, 777 and 99) and commands that end post nothing.
- The notification's title is the terminal's title, and its body is the terminal's folder as the toolbar shows it.
- A terminal posts one notification per attention mark. More bells post nothing until the mark clears.
- The app also asks for the window's attention. The Dock icon bounces once on macOS, X11 gets the urgency hint, and Wayland gets nothing.
- A click on the notification activates the terminal's window and makes the terminal the focused terminal. A minimized terminal is restored first. On Wayland the window may stay behind, marked as demanding attention. When the terminal is gone, the click only activates the app.
- The app removes the notification when the mark clears or the terminal closes.
- macOS posts notifications only from an app bundle. `macos/bundle.sh` builds `Ruta.app` with the bundle identifier `io.github.janlonden.ruta` and signs it ad hoc, and `open` starts it. Started with `cargo run`, the app posts no notification and only bounces the Dock icon. `docs/adr/0003-a-local-app-bundle-for-notifications-on-macos.md` has the reasons.
- On Windows a notification shows Ruta's name and icon through the Start menu shortcut that `install.ps1` adds, which carries the app's ID `io.github.janlonden.ruta`.
- Claude Code rings the bell when it waits for the user only with `"preferredNotifChannel": "terminal_bell"` in its settings. By default it sends nothing to a terminal it doesn't recognise.

## Minimized terminals

- Minimizing takes a terminal out of the grid. Its process keeps running, and its neighbours share its cells.
- The minimized bar at the right end of the toolbar lists the minimized terminals. It is empty when no terminal is minimized.
- The minimized bar takes at most half of the toolbar's width right of the sidebar's labels. A title longer than 24 characters ends in an ellipsis. The mark and the key never shorten.
- The bar shows as many whole entries as fit, from the start, and leaves out the rest from the end. A terminal keeps its position and its restore key when the bar leaves it out, and a terminal minimized into a full bar is left out at once.
- A "+N" entry at the end counts the terminals the bar leaves out. Its mark is the most urgent of their marks: attention, then ended, then running, then idle. A click on it opens the command palette, which lists the minimized terminals first. A right-click on it does nothing.
- Restoring a terminal gives it back its old rectangle, cut out of the terminals that grew into it. When that isn't possible, it is placed as a new terminal is: it takes the largest hole, or splits the focused terminal along its longer side when the grid has no hole.

## Toolbar

- The toolbar is the top 40 pixels of the window. On macOS it takes the place of the title bar, and the system's close, minimize and zoom buttons sit at its left end.
- On Windows the toolbar takes the place of the title bar too, and Ruta draws minimize, maximize and close at its right end, after the minimized bar. They look as Windows 11 draws them: each 46 pixels wide and as high as the toolbar, with a glyph of Segoe Fluent Icons, a faint background under the pointer and red behind close. Maximize shows the restore glyph while the window is maximized. A system without Segoe Fluent Icons, such as Windows 10, gets the glyphs drawn as lines. Windows itself handles a click on a button, so Windows 11 shows its snap layouts while the pointer is over maximize.
- Above the sidebar the toolbar has the sidebar's two labels. In the middle it shows the focused terminal's folder, with `~` for the home folder, then the branch of its repo, and the "Commands" label. At its right end it has the minimized bar, and after it the update pill while there is an Update (see "Updates").
- The branch is dim, like the folder. A detached HEAD shows the first 7 characters of its commit hash, a repo without commits shows the branch it will commit to, and a folder outside a repo shows no branch. The sidebar reads the branch with the changes, from one `git status`, so a `git switch` shows when the changes list updates.
- The middle keeps at least the whole "Commands" label with its key, 12 characters of the folder and 16 characters of the branch. A branch that is too long ends in an ellipsis. A folder that is too long starts with one, as in `…/ruta.worktrees/toolbar-fix`, because the end names the folder. The update pill's icon has the one tooltip of the toolbar (see below). The palette shows the full titles, and the sidebar's file tree shows the folder.
- As the window narrows, the toolbar gives up space in this order. The window buttons on Windows keep their width, and the other items share the rest. No two items overlap, and none passes the window's edge.
  1. The minimized bar shrinks to its cap.
  2. The branch shortens down to 16 characters.
  3. The folder shortens down to 12 characters.
  4. The minimized bar leaves out entries from the end until only "+N" is left.
  5. The branch hides.
  6. The folder hides.
  7. The "Commands" label drops its key, and then hides.
  8. The update pill drops its label and shows only an icon, with the version in a tooltip.
- The widths of 12, 16 and 24 characters are those of SF Mono at 12 pixels, and they grow with the font size like the other toolbar sizes.
- Dragging the toolbar moves the window. A double click on it does what a double click on a title bar does on the system, and on Windows it maximizes the window or restores it.

## Sidebar

- The sidebar is on the left of the window, from the toolbar down to the bottom. It follows the focused terminal's folder, and updates when the folder changes. A repo made in the folder, such as by `git init`, shows its branch and changes without a change of folder.
- When the sidebar can't watch its folder, such as at the inotify limit on Linux, it still lists the folder when it moves there, but files that change on disk don't show by themselves. Under its entries it says so in dim text, with the reason. The text goes when the sidebar moves to another folder.
- The sidebar shows either the file tree or the changes list. The toolbar has two labels above the sidebar, "Files" and "Changes" with the number of changed files. The label of the current view is marked, and a click on the other label switches to it.
- The file tree is rooted at the root of the git repo or worktree. Outside a repo it is rooted at the folder itself.
- The file tree hides git-ignored files by default, and a command shows them. It always shows dotfiles.
- "Close all folders" closes every open folder of the file tree. The selection moves to the entry at the root that held it, and the changes list keeps its selection.
- The changes list shows staged, unstaged and untracked files with their added and removed line counts.
- Typing a letter in either view selects the next visible entry whose name starts with the typed text. Each letter extends the text, and a pause of one second starts it over. Typing filters nothing out and opens no folder. In the changes list the name is the file name without its folder.
- The sidebar is read-only. It has no staging, committing, discarding or editing.
- A file and a diff open in the preview, a sheet over the grid (see "Look"), and Esc closes it. Text has syntax highlighting, images are shown, Markdown is rendered (see "Rendered Markdown"), and a diff is unified, also for a Markdown file.
- `⌘F` on macOS and `Ctrl+F` on Linux and Windows open the search of a text preview, which GPUI Kit's editor draws. On rendered Markdown the key first switches the preview to source. Enter moves to the next match. Esc closes the search, also while the keyboard is in the text, and a second Esc closes the preview. The search has no replace field, because the preview is read-only. A diff and an image have no search.
- A text file has line numbers and no box. The text and the line numbers sit straight on the sheet, with its background. The source of a Markdown file and a diff that GPUI Kit can't read, which shows as text, look the same.
- The preview has two actions: "copy path" and "open in editor". A Markdown file has a third, which switches between rendered and source. They are pills in the row under the preview's body (see "Look"). The editor command is a setting, and it runs in a new terminal with the path quoted for that terminal's shell. An empty or blank editor command is a problem of the config file. The new terminal starts in the root of the file tree, or in the file's folder when the sidebar has no root. On macOS and Linux its default is `${EDITOR:-vi}`, which the login shell expands, so an `EDITOR` set in the shell's startup files counts. PowerShell and cmd can't expand that, so on Windows Ruta reads `EDITOR` itself and runs `edit`, Microsoft Edit, when it is unset or empty. On Windows the line ends with `\r`, the byte of the Enter key, because ConPTY may read a line feed as another key. On macOS and Linux it ends with `\n`.
- "Show in file manager" selects the file in Finder on macOS and in File Explorer on Windows, and asks the file manager over the desktop portal on Linux. "Open with default app" opens the file with the system's app for its type. Both act on the file in the preview or the selected sidebar entry, and the preview shows no label for them.

## Keyboard

The app uses direct chords and no leader key. Every binding is changeable in the config file. The mouse reaches every action that has a key (see "Mouse").

| Action | macOS default | Linux default | Windows default |
| --- | --- | --- | --- |
| Command palette | `⌘⇧P` | `Ctrl+Shift+P` | `Ctrl+Shift+P` |
| Find a file | `⌘P` | `Ctrl+Shift+Alt+P` | `Ctrl+Shift+J` |
| New terminal | `⌘T` | `Ctrl+Shift+T` | `Ctrl+Shift+T` |
| Split side by side | `⌘D` | `Ctrl+Shift+D` | `Ctrl+Shift+D` |
| Split one above the other | `⌘⇧D` | `Ctrl+Shift+Super+D` | `Ctrl+Shift+S` |
| Close terminal | `⌘W` | `Ctrl+Shift+W` | `Ctrl+Shift+W` |
| Minimize terminal | `⌘M` | `Ctrl+Shift+M` | `Ctrl+Shift+M` |
| Zoom or unzoom terminal | `⌘⇧Enter` | `Ctrl+Shift+Enter` | `Ctrl+Shift+Enter` |
| Restore minimized terminal 1 to 9 | `⌘1` to `⌘9` | `Ctrl+Alt+1` to `Ctrl+Alt+9` | `Alt+1` to `Alt+9` |
| Focus left, down, up, right | `⌘⌥` + arrows | `Ctrl+Shift+Alt` + arrows | `Ctrl+Shift+Alt` + arrows |
| Swap with the neighbour | `⌘⌥⇧` + arrows | `Ctrl+Shift+Super` + arrows | `Ctrl+Alt` + arrows |
| Move the right or bottom edge one cell in the arrow's direction | `⌘⌃` + arrows | `Ctrl+Shift` + arrows | `Ctrl+Shift` + arrows |
| Distribute evenly | `⌘E` | `Ctrl+Shift+E` | `Ctrl+Shift+E` |
| Increase font size | `⌘=` | `Ctrl+Alt+=` | `Ctrl+=` |
| Decrease font size | `⌘-` | `Ctrl+Alt+-` | `Ctrl+-` |
| Reset font size | `⌘0` | `Ctrl+Alt+0` | `Ctrl+0` |
| Enter or leave full screen | `⌃⌘F` | `F11` | `F11` |
| Open the config file | `⌘,` | `Ctrl+Alt+,` | `Ctrl+,` |
| Show or hide the sidebar | `⌘B` | `Ctrl+Shift+B` | `Ctrl+Shift+B` |
| Show the file tree and move the keyboard there | `⌘⇧E` | `Ctrl+Shift+Super+E` | `Ctrl+Shift+L` |
| Show the changes list and move the keyboard there | `⌘⇧G` | `Ctrl+Shift+G` | `Ctrl+Shift+G` |
| Copy and paste in a terminal | `⌘C`, `⌘V` | `Ctrl+Shift+C`, `Ctrl+Shift+V` | `Ctrl+Shift+C`, `Ctrl+Shift+V` |
| Select all in a terminal | `⌘A` | `Ctrl+Shift+A` | `Ctrl+Shift+A` |
| Find in a terminal's scrollback | `⌘F` | `Ctrl+Shift+F` | `Ctrl+Shift+F` |
| Clear the scrollback | `⌘K` | `Ctrl+Shift+K` | `Ctrl+Shift+K` |
| Scroll the scrollback up or down one page | `⇧PageUp`, `⇧PageDown` | `Shift+PageUp`, `Shift+PageDown` | `Shift+PageUp`, `Shift+PageDown` |
| Scroll to the top or the bottom of the scrollback | `⌘Home`, `⌘End` | `Ctrl+Shift+Home`, `Ctrl+Shift+End` | `Ctrl+Shift+Home`, `Ctrl+Shift+End` |
| Copy path, in the sidebar or the preview | `⌘⇧C` | `Ctrl+Shift+Alt+C` | `Ctrl+Shift+Y` |
| Open in editor, in the sidebar or the preview | `⌘O` | `Ctrl+Shift+O` | `Ctrl+Shift+O` |
| Switch a Markdown file between rendered and source, in the preview | `⌘⇧V` | `Ctrl+Shift+Alt+V` | `Ctrl+Shift+R` |
| New window | `⌘N` | `Ctrl+Shift+N` | `Ctrl+Shift+N` |
| Quit | `⌘Q` | `Ctrl+Shift+Q` | `Ctrl+Shift+Q` |

On Linux the defaults use Ctrl+Shift where macOS uses Cmd, with ten exceptions. Swapping uses Super, because Ctrl+Shift+Alt and an arrow moves the focus. Restoring uses Ctrl+Alt and a digit, because GPUI on Linux reports Ctrl+Shift+1 as the symbol that Shift and 1 type, such as `ctrl-!`, so the config check refuses Shift with a digit there. The three font size keys use Ctrl+Alt for the same reason, because `Ctrl+Shift+0` would be refused, and the other two follow it. Showing the file tree and moving the keyboard there uses `Ctrl+Shift+Super+E`, because `Ctrl+Shift+E` distributes evenly. Splitting one above the other uses `Ctrl+Shift+Super+D`, because `Ctrl+Shift+D` splits side by side. Copying a path uses `Ctrl+Shift+Alt+C`, because `Ctrl+Shift+C` copies in a terminal. Switching a Markdown file between rendered and source uses `Ctrl+Shift+Alt+V`, because `Ctrl+Shift+V` pastes in a terminal. Finding a file uses `Ctrl+Shift+Alt+P`, because `Ctrl+Shift+P` opens the command palette. Full screen uses F11, as GNOME Terminal and Konsole do, so F11 doesn't reach a program in a terminal there. Opening the config file uses `Ctrl+Alt+,`, like the font size keys.

On Windows the defaults are the Linux ones, except where those use Super, or Ctrl+Alt with a key that types a character. Windows reserves most chords with the Win key, and it reports AltGr as Ctrl+Alt, so a binding of `Ctrl+Alt+2` would take the `@` that AltGr+2 types on a Swedish layout. Arrows type no character, so swapping uses Ctrl+Alt and an arrow. Restoring uses Alt and a digit, which PowerShell and readline read as a digit argument that few people use. The font size keys and opening the config file use Ctrl alone, as Windows Terminal does. Splitting one above the other uses `Ctrl+Shift+S`, showing the file tree `Ctrl+Shift+L`, finding a file `Ctrl+Shift+J`, copying a path `Ctrl+Shift+Y`, and switching Markdown between rendered and source `Ctrl+Shift+R`. The config check refuses a key with Ctrl+Alt and a key that types a character on Windows. It accepts Shift with a digit there, because GPUI on Windows loads a binding through the keyboard layout, so `Ctrl+Shift+1` matches. A key label on Windows writes the Win key as `Win+` where Linux writes `Super+`.

Renaming a terminal, showing git-ignored files, closing all folders, showing a file in the file manager, opening it with the default app and "About Ruta" have no default key. The command palette runs them.

`⌘B` keeps the view the sidebar last had. `⌘⇧E` and `⌘⇧G` show the sidebar when it is hidden, and do nothing when their view already has the keyboard.

`⌘⌥←` in a terminal on the left edge of the grid moves the keyboard to the view the sidebar shows. It does nothing when the sidebar is hidden. The focused terminal stays the same, so the sidebar keeps its folder. In the sidebar, `⌘⌥→` returns the keyboard to the focused terminal, and the other three focus keys do nothing. In the preview the four focus keys do nothing. A window key that changes the arrangement or moves the keyboard to a terminal or the sidebar closes the preview first, and its command runs from where Esc gives the keyboard back. These are new terminal, the two splits, close, swap, resize, distribute evenly, minimize, zoom, restore, rename, `⌘⇧E` and `⌘⇧G`. A click in the sidebar gives it the keyboard while the preview stays open. From there `⌘⌥→`, `⌘B` and Esc give a terminal the keyboard, so they close the preview first too, and their command runs from the sidebar. "Open in editor" and "Open the config file" close the preview when their terminal opens. Restoring a minimized terminal closes the preview in every way: its key, its palette entry, a click in the minimized bar, Restore in its context menu and a click on its notification. The other window keys leave the preview open with the keyboard.

In the sidebar, the arrow keys move the selection and open or close a folder, Enter opens the preview or the diff, letters jump to an entry, and Esc returns the keyboard to the focused terminal. Esc closes the preview. In a text preview, GPUI Kit binds the search keys, and the config file doesn't change them. In the palette and the file search, the up and down arrows move the selection, Enter runs the selected entry or opens the selected file, and Esc closes the list. These keys are commands too, so the config file can change them.

In a terminal, a few keys send the line-editing bytes that other terminals send. They aren't commands, so the config file doesn't list them, and a command bound to the same key in the config file wins.

| Key | Sends | Effect in zsh and bash |
| --- | --- | --- |
| `⌘←` (macOS) | `^A` | Moves to the start of the line |
| `⌘→` (macOS) | `^E` | Moves to the end of the line |
| `⌘⌫` (macOS) | `^U` | Clears the line in zsh, and the text before the cursor in bash |
| `⌥←`, `⌥→` (macOS) | `ESC b`, `ESC f` | Moves one word back or forward |
| `⌥⌫` (macOS) | `ESC DEL` | Deletes the word before the cursor |
| `Ctrl+Backspace` | `^W` | Deletes the word before the cursor |

Other Cmd chords send nothing to the shell.

The rename field, the queries of the palette and the file search, and the field of the search row edit as a macOS, Linux or Windows text field does. They have a caret, selection with Shift, `⌘A`, `⌘C`, `⌘V`, `⌘X`, undo and input methods. `⌘←` and `⌘→` move to the start and the end, `⌥←` and `⌥→` move one word, `⌥⌫` and `Ctrl+Backspace` delete the word before the caret, and `⌘⌫` deletes the text before it. On Linux and Windows `Ctrl+←` and `Ctrl+→` move one word. A field's keys win over a command bound to the same key in the config file while the field has the keyboard, and other chords reach the window. A right-click in a field does nothing. The rename field opens with its text selected, so typing replaces it. macOS takes `Ctrl+←` and `Ctrl+→` for switching Spaces unless that system shortcut is off.

On Linux and Windows, Alt and a key that types a character send ESC and that character, so `Alt+B` sends `ESC b` and `Alt+Shift+B` sends `ESC B`, as GNOME Terminal, Konsole and Windows Terminal do. Alt and an arrow sends the xterm sequence there, so `Alt+←` sends `ESC [1;3D` and `Alt+→` sends `ESC [1;3C`. On macOS, Option and such a key types the character of the layout, such as `å`, unless the setting `option-as-meta = true` makes Option send ESC and the character the key types without Option, as Alt does on Linux. The setting doesn't change the Option keys in the table above. While an input method such as a Chinese or Japanese input source is active on macOS, it takes Option and a letter first, so the key types the character even with the setting on.

Windows reports AltGr as Ctrl+Alt. Ctrl+Alt and a key that types a character there types that character, so AltGr+E types `€` on a Swedish layout and AltGr+Q types `@` on a German one. A Ctrl+Alt chord that types no character keeps its bytes: Ctrl+Alt and an arrow sends the xterm sequence, and Ctrl+Alt and a letter that has no AltGr character sends the letter's control code. On macOS and Linux, Ctrl+Alt and a letter always sends the control code.

A program can turn on the Kitty keyboard protocol, as Claude Code, fish and Neovim do, and Ruta then sends the protocol's sequences for the keys that legacy bytes can't tell apart. Claude Code asks for it at startup, so Shift+Enter there sends `ESC [13;2u` and adds a new line, where plain Enter sends a return. Esc sends `ESC [27u`. Enter, Tab and Backspace with a modifier send their code and the modifier, as in `ESC [9;2u` for Shift+Tab. Ctrl with a key that types a character sends the key's code, so `Ctrl+C` sends `ESC [99;5u`. Alt does the same where Alt is Meta. Insert, Delete, Page Up, Page Down and the function keys with a modifier send xterm's sequence with the modifier, and F3 sends `ESC [13~` there. When the program asks for alternate keys, a letter with Shift adds its upper case, as in `ESC [97:65;6u` for `Ctrl+Shift+A`. These keys keep their bytes:

- Keys with no modifier, other than Esc. When the program asks for every key as a sequence, Enter, Tab and Backspace send theirs too.
- Arrows, Home and End, whose xterm sequences already carry the modifier.
- The keys in the table above, and AltGr on Windows.
- Keys that type text with no modifier or with Shift. The input handler writes them, so dead keys and input methods can compose, even when the program asks for every key as a sequence.

Ruta sends no key release, no associated text and no key of the base layout.

## Command palette

`⌘⇧P` opens the palette. It lists every command except itself with its key, and one entry per minimized terminal. The entry of a minimized terminal restores it and shows the key that restores its position in the minimized bar, so the restore commands appear as these entries and not on their own. The palette leaves out the commands that work only inside the palette, the sidebar, or the preview.

"About Ruta" shows a dialog with the name Ruta, "Version" and the version number, and one "OK" button. Linux and Windows have no menu bar, so on those two the palette is the way to see the version. The macOS app menu's "About Ruta" runs the same command. macOS and Windows show the system's dialog. On Linux Ruta draws it as a box over the grid, as it draws the confirmation, and Enter and Esc close it.

The palette shows at most 12 rows. The wheel and a trackpad scroll them, as in VS Code's palette, and stop at the first and the last row without wrapping. A trackpad's small steps add up to whole rows, so a slow swipe scrolls too. A scroll leaves the selection on its entry, even when that entry scrolls out of view. An arrow key then moves the selection from that entry and scrolls it back into view, and a change to the query shows the best match at the top, selected. The wheel over the palette doesn't reach the terminal or the preview under it.

Esc closes the palette, and the keyboard returns to where it was when the palette opened: a terminal, the sidebar or the preview. An entry runs from there too, as its key would. The file search and the context menu return the keyboard the same way. A window key pressed while one of them or the rename field is open closes it first, and its command runs from where the keyboard returns. A box over the grid and the preview keep the keyboard when the shell of another terminal exits.

## Find a file

- `⌘P` opens the file search over the grid. It works whether the sidebar is shown or hidden.
- It searches the files that the file tree of the focused terminal shows: the same root, and git-ignored files only when the file tree shows them.
- The search matches the typed letters in order anywhere in the path, with gaps allowed, ignoring case. A match with more of the letters in the file name ranks higher, so matches in the file name rank above matches in the folders. Among equal matches the shorter path comes first.
- Files are read in the background and results appear as they are found. The search stops at 100,000 files and says so.
- Enter opens the file in the preview. Esc on that preview gives the keyboard back to the focused terminal.
- The file search shows at most 12 rows, and the wheel scrolls them as it scrolls the palette's rows.

## Rendered Markdown

- A file whose extension is `.md` or `.markdown`, in any case, opens rendered when it comes from the file tree or the file search. An `.mdx` file and a file without an extension open as source. A diff of a Markdown file is a unified diff, as for any file.
- Rendered Markdown has the text preview's limits. A file over 2 MB or 50,000 lines gets the same message.
- The preview doesn't reload a file that changes on disk, rendered or not.
- `⌘⇧V` on macOS, `Ctrl+Shift+Alt+V` on Linux and `Ctrl+Shift+R` on Windows switch between rendered and source. The switch's pill under the preview's body shows the action as "Source" while the file is rendered and as "Rendered" while it shows source. Every file opens rendered, and the switch lasts while that file is in the preview. The palette leaves the command out, as it does the other preview commands.
- On rendered Markdown, `⌘F` on macOS and `Ctrl+F` on Linux and Windows switch to source and open the search. The file stays as source after Esc closes the search.
- The arrows scroll one line of the prose. `PageUp`, `PageDown` and Space scroll one page. `Home`, `End`, `⌘↑` and `⌘↓` scroll to the top or the bottom.
- The wheel scrolls over the text and in the space beside it, as far for each step.
- The mouse selects text, and `⌘C` on macOS and `Ctrl+Shift+C` on Linux and Windows copy it as plain text.
- A link to an `http` or `https` URL opens in the default browser. A relative link to a file opens that file in the preview: rendered when it is Markdown, and otherwise as a text, an image or a message, as from the file tree. A link to a missing file shows "The file `<path>` doesn't exist." A link to a folder opens it in the file manager. A `#heading` link scrolls the heading to the top. Its anchor is the heading's text in lower case, without punctuation and with a hyphen for each space, and a repeated heading's anchor ends in `-1`, `-2` and on, as on GitHub. A link to a heading in another file, such as `other.md#part`, opens that file at its top. Only the left button follows a link. Other schemes, such as `mailto:`, go to the system's app for the scheme. A relative link resolves against the Markdown file's folder.
- Following a link replaces what the preview shows. The preview keeps no history, and Esc closes it. The sidebar selection doesn't change.
- The pointer cursor shows over a link, and a tooltip with the link's target shows after the hover delay. The first version shows the tooltip on the next frame, with no delay, because GPUI Component's `TextView::link_tooltip` has none and keeps one tooltip per link that Ruta can't reset when the pointer leaves.
- An image with a relative path resolves against the Markdown file's folder. A remote image isn't loaded, and its alt text shows in its place, so opening a file never reaches the network. An image wider than the text, which lies 24 pixels inside each side of the sheet, scales down to the text's width, and a smaller image shows at its own size.
- A code block has the text preview's syntax highlighting and colors.
- YAML frontmatter shows at the top, with its keys in one column and its values in the next.
- A task list item shows a checkbox in place of its bullet, and a click doesn't change it, because the preview is read-only. Ruta draws a list with a task list item itself, because GPUI Kit fills a done task's checkbox with the link color. The text of each item is still GPUI Kit's, with its bold text, inline code, links and images. A drag selects text in an item and across items, and a drag across the whole list copies the text of every item. Jan accepted one limit on 2026-12-03: a drag from a paragraph above a task list into an item's text copies the part of the item before the paragraph, because GPUI Kit orders nested text views first.
- HTML in a Markdown file shows as its source text.
- GPUI Component's `TextView::markdown` draws rendered Markdown. GPUI Kit already brings in GPUI Component.

## Mouse

The mouse can do everything the keyboard can, except the sidebar's letter jump and the keys that dragging replaces (resize and swap). Renaming is in the context menu and the palette. Showing git-ignored files is only in the palette.

- Dragging an edge resizes with snapping. Dragging a title onto another terminal swaps the two. Clicking a minimized terminal restores it.
- Dropping files from Finder, a Linux file manager or File Explorer on a terminal, or a sidebar entry (file or folder), types their absolute paths into it as pasted text, so bracketed paste mode applies. The terminal becomes the focused terminal and gets the keyboard. While such a drag is over a terminal, it has the tint of a terminal that a dragged title would swap with. A drag that ends elsewhere does nothing, and so does a drop of a sidebar entry after the sidebar listed its entries again during the drag. GPUI hovers nothing while the last input was a key, so a drop of files lands only after the pointer has moved over the window since the last key. The paths are apart by spaces, a space follows the last one, and a path of plain characters is typed as it is, so a dropped program runs. Each path is quoted for the terminal's shell (see "Terminal features"):
  - A POSIX shell gets a path with a character that it reads in a special way in single quotes. A path with a control character, such as a tab, or with bytes that aren't UTF-8 is in the ANSI-C quotes `$'…'` of bash and zsh, with escapes, so the typed path is exact and no control character reaches the shell.
  - PowerShell gets single quotes, with each `'` doubled. PowerShell reads the curly single quotes as `'`, so those are doubled too. A path with a control character is in double quotes, with `` `u{…} `` for the character and a backtick before `` ` ``, `$` and each double quote.
  - cmd gets double quotes. cmd expands `%NAME%` inside them, so each `%` goes outside the quotes behind a `^`, as in `"C:\100"^%".txt"`. A program reads `\"` as a quote character, so the backslashes before a closing quote are doubled.
- The first click on a terminal that isn't focused, with the left, middle or right button, only focuses it. It doesn't select text and doesn't reach a program in mouse mode.
- A right-click on a terminal's title row focuses that terminal and opens the context menu. Its entries are New terminal, Split side by side, Split one above the other, Minimize, Zoom, Close, Rename and Distribute evenly, each with its key. A right-click on a minimized terminal in the minimized bar offers Restore and Close. A right-click on a sidebar entry offers Copy path, Open in editor, Show in file manager, Open with default app and Close all folders.
- The context menu is a box over the grid, like the palette. The up and down arrows move the selection, Enter runs it, and Esc or a click outside closes it.
- A right-click in a terminal's text goes to the program when it has mouse mode on, and does nothing otherwise.
- A terminal's text has three kinds of link: an `http` or `https` URL that the terminal finds in the text, an OSC 8 hyperlink that a program printed, and a path to a file. The terminal finds no other scheme in plain text. While `⌘` on macOS or Ctrl on Linux and Windows is held with no other modifier, the link under the pointer gets an underline and the pointer cursor shows. A click with that modifier opens the link, as in Ghostty: `http` and `https` in the default browser, and another scheme of an OSC 8 hyperlink, such as `mailto:` or `file:`, in the system's app for the scheme, as a link in Rendered Markdown does. The click opens the link also while a program has mouse mode on, and the program gets no report of it. A plain click still selects text. A URL that wraps onto the next line is one link. A period, a comma, a colon, a semicolon, a question mark, an exclamation mark or a quote at the end of a URL is not part of it, and neither is a closing parenthesis or bracket without an opening one in the URL. Only the terminal with the keyboard shows a link, because the first click on another terminal only focuses it.
- A path to a file in a terminal's text, such as `src/grid.rs` in Claude Code's output, is a link with the same modifier, underline and pointer cursor. A click with the modifier opens the file in the preview, as a click from the file tree does: rendered when it is Markdown, and otherwise as a text, an image or a message. Esc on that preview gives the keyboard back to the terminal. A path can be absolute, start with `~/`, or be relative to the terminal's folder: the folder of the command in the foreground, or of the shell while it is idle, which the sidebar follows. White space, a quote, a backtick, a bracket, a comma, a semicolon or a colon ends a path, and a period, a question mark or an exclamation mark at its end is not part of it. So a `:line` or `:line:column` suffix, as in `src/grid.rs:42:7`, is not part of the link, and the file opens at its top. A path with a space or a colon in a name is not found. On Windows a path can also start with a drive, as in `C:\` or `C:/`, or with `\\`, and `~\` is the home folder. A backslash separates folders, and the colon after a drive letter is part of the path. macOS and Linux don't read a drive.
- Text is a link only when it names a file that exists. A folder is not a link. The terminal checks the file system off the main thread when the modifier goes down over the text, when the pointer moves onto another path with the modifier held, and when the terminal gets the keyboard with the modifier held, so the second click on a terminal that the first click focused opens the path. While the pointer stays on one path, the terminal checks it once. The terminal reads its folder once when the modifier goes down, so a change of folder while the modifier is held counts from the next press. A click with the modifier on a path that the check hasn't shown as a link does what it does on other text.
- On macOS the menu bar lists the commands with their keys. The app menu has About Ruta, Settings… and Quit. Settings… is "Open the config file". File has New window, New terminal, Split side by side, Split one above the other and Close terminal. Edit has Copy, Paste, Select all, Find and Clear scrollback. Copy and Paste act on a text field while it has the keyboard. View has Show or hide the sidebar, Show file tree, Show changes list, Command palette, Find a file, Distribute evenly, Increase font size, Decrease font size, Reset font size and Enter or leave full screen. Window has Minimize terminal, Zoom terminal, one entry per minimized terminal, and the system's Minimize and Zoom. The config file doesn't change the menu bar. Linux and Windows have no menu bar.
- In the sidebar a click selects an entry and moves the keyboard to the sidebar. A double click opens the preview of a file or the diff of a change. A click on a folder's arrow, or a double click on its name, opens or closes it, as Enter does. Dragging an entry onto a terminal types its path. The wheel scrolls. The sidebar scrolls the selected entry into view only when the selection moves: by a key, by a click, or because a new listing moved the entry to another line. A new listing that leaves the selected entry on its line keeps the scroll the wheel set, so the sidebar doesn't jump back while a build writes files.
- The toolbar has a "Commands" label to the right of the focused terminal's folder, with the palette's key. A click on it opens the command palette.
- The search row has a "close" label at its right end, with `Esc` as its key.
- The preview's title row has a "Close" pill at its right end, with `Esc` as its key. The row under its body has the pills "Copy path" and "Open in editor", and for a Markdown file the pill that switches between rendered and source. A click on a pill runs its action, also while the sidebar has the keyboard. A click on a sidebar entry while the preview is open replaces the preview with that entry's.
- A click on the veil beside the preview's sheet closes the preview, and the keyboard returns to where Esc would give it back. The terminals under the veil take no clicks while the preview is open.
- The confirmation dialog has "Close" and "Cancel" buttons, or "Quit" and "Cancel" when the app quits, and Enter and Esc still work. A click on a palette or file search entry runs or opens it, and a click outside closes the list.
- The pointer cursor shows over clickable labels and menu entries. The entry under the pointer in the context menu, the palette, the file search and the sidebar has the faint gray background of a selected entry. Nothing else reacts to hover, except a link in a terminal's text while `⌘` or Ctrl is held.

## Config

All settings live in one TOML file, `~/.config/ruta/config.toml`, or `$XDG_CONFIG_HOME/ruta/config.toml` when `XDG_CONFIG_HOME` is set and not empty. On Windows the file is `%APPDATA%\ruta\config.toml`. The file holds grid size, keys, font with its fallbacks, colors, the editor command (see "Sidebar"), the shell (see "Terminal features"), `option-as-meta` (see "Keyboard") and `check-for-updates` (see "Updates"). The app reloads the file when it changes. The app never writes the file. `font.size` is from 6 to 72 pixels, and the font size commands change the size without touching the file (see "Look").

"Open the config file" runs the editor command on the file in a new terminal that splits the focused terminal and starts in the file's folder. When the file's folder doesn't exist, the app makes it first, so the editor can save the file. When the folder can't be made, the terminal starts in the home folder, and the editor says why it can't save. The app still never writes the file.

## Windows and quitting

- The app can have several windows. Each has its own toolbar, grid and sidebar. There are no workspaces and no tabs.
- A new window opens one terminal in the folder of the active window's focused terminal, as a new terminal does. With no Ruta window active, such as with every window closed, it opens in the home folder.
- Quitting ends the processes, and asks for confirmation only when a command is running. No background process keeps terminals alive.
- The saved windows are in `~/Library/Application Support/ruta` on macOS, in `$XDG_STATE_HOME/ruta` or `~/.local/state/ruta` on Linux, and in `%LOCALAPPDATA%\ruta` on Windows. The home folder is `HOME`, or `USERPROFILE` on Windows, and the toolbar writes it as `~` with the platform's separator after it, such as `~\code` on Windows.
- A launch restores the windows, the rectangles, the folders, the renames, which terminals were minimized, and whether each window's sidebar was shown and which view it had. It also restores the change to the font size, which belongs to the app and not to a window. It doesn't restore processes or scrollback.

## Look

The look is variant C of the look prototype, with the hairlines taken out as in variant AB of the borderless prototype.

- One monospace font at one size draws everything, with two exceptions in Rendered Markdown. It draws its prose in the system's sans-serif at its own sizes, and its code blocks and inline code in the one font. The label that names a code block's language is in the one font at a fixed 12 pixels, which the font size commands don't change. The default is 12 pixels, in SF Mono on macOS, DejaVu Sans Mono on Linux, and Cascadia Mono on Windows. Windows 11 has Cascadia Mono through Windows Terminal. GPUI draws a family that isn't installed with a proportional font, so a Windows without Cascadia Mono gets Consolas. Text has two other weights. Medium is on the titles of the terminals, the current label of the sidebar, the last key of a key label, the question of the confirmation, the file's name in the preview's title row, and the head row of a table and the headings of levels 4 to 6 of Rendered Markdown. Semibold is on the headings of levels 1 to 3 of Rendered Markdown. A line of terminal text is 1.5 times the font size high.
- Ruta draws joining characters itself so that they meet across lines and columns, and takes every other character from the font. They are the block elements, the box-drawing characters and the Powerline arrows. Their straight edges land on whole device pixels, a light line is 1 pixel thick at the default font size and grows with the font size, a heavy line is twice that, and bold text doesn't change them. The shades fill the character cell with the text color at 25, 50 and 75 percent opacity.
- `font.fallbacks` lists families that draw a character the font lacks, such as an emoji or a Nerd Font icon, tried in order before the platform's own fallback. It is empty by default. The platform skips a family that isn't installed, and the config check doesn't call it a problem, because the same file often moves between machines with different fonts. In a terminal a fallback character takes the cells that its width says. GPUI Kit's diff view measures the width of its lines without the fallbacks, so a line with an emoji may measure a little short.
- A key label, such as `⇧⌘P` beside a palette entry, has two tones. The modifiers are dim, and the last key has the text color and medium weight. On macOS a small gap, 0.3 times the font size, follows each modifier symbol, as in the key labels prototype. The palette, the context menu, the minimized bar, the "Commands" label and the preview draw their keys this way.
- "Increase font size" and "Decrease font size" change the font size by 1 pixel, and "Reset font size" clears the change. The font size stays from 6 to 72 pixels, and a command that would pass a limit does nothing. The change applies to every window and to all text: the terminals, the toolbar, the sidebar, the palette, the file search and the preview. The label of a code block's language in Rendered Markdown is the one text that keeps its size. The terminals keep their rectangles, so a larger font gives each one fewer columns and rows of text, and each shell gets its new size.
- The app saves the change, not the resulting size, in the state file next to the saved windows. The font size is the `font.size` setting plus that change, kept within 6 to 72 pixels, so an edit of `font.size` moves the font size and keeps the change. The app never writes `config.toml`.
- The title row, the preview's two rows, the sidebar width, the row height of the sidebar and of the lists, the widths of the palette, the file search, the context menu and the confirmation, and the toolbar height scale with the font size divided by 12, and the toolbar is never below 40 pixels because of the macOS window buttons. The gaps, corners and padding keep their pixel sizes.
- No hairline is drawn anywhere. Gray backgrounds set the parts of the window apart.
- Every terminal has a background and corners of 8 pixels. A terminal without the focus is one step brighter than the window, and the focused terminal is two steps brighter. Terminals are 6 pixels apart.
- In a terminal without the focus the title is dim. Everything under the title row is drawn at full opacity, as in the focused terminal.
- The toolbar and the sidebar have the window's background, and no line separates them from the grid.
- Nothing is drawn during a resize: no grid lines and no size. The terminals follow the edge and stop at the cells.
- The accent color marks a running terminal, the selected text, and the terminal that a dragged title would swap with.
- A selected entry of the sidebar, the palette or the file search has a faint gray background. While the sidebar has the keyboard, its selected entry has the focused terminal's background.
- The palette, the file search, the context menu, the rename field, the confirmation and the problems with the config file or a shell are boxes over the grid. The rename field takes the place of the title in the terminal's title row. Each of the other five is a box with a shadow under it. In dark mode the box is one step brighter than the focused terminal, and in light mode it is white like the focused terminal.
- The preview is a sheet over the middle of the grid. The terminals stay drawn behind a veil, which is the window's background at 72 % opacity. The sheet has the focused terminal's background, the corner of a box and the shadows of a box over the grid. It has one size for text, Rendered Markdown, a diff, a message and an image drawn no wider than its body. It is at most 700 pixels wide at the default font size, which holds a text file's line numbers of up to four digits and 80 characters on one row, and its width grows with the font size. An image drawn wider widens the sheet (see below). The sheet sits in the middle of the grid with 28 pixels above and below, and keeps 28 pixels at each side when the grid is narrower. The preview is not a box over the grid.
- The sheet's title row is 44 pixels high. The file's name, in medium weight, and its folder, in dim text, are in the middle of it, and "Close" is alone at its right end, 12 pixels from the sheet's edge. A folder too long for the row starts with an ellipsis, as in the toolbar, and never pushes "Close" out of the sheet. Once the name and the folder fill the row, the name moves left of the middle. The body lies 12 pixels from the sheet's left and right edges, as a terminal's text does. Under it a row 48 pixels high holds the other actions in the middle, 8 pixels apart. When the actions with their keys are wider than the sheet less 12 pixels at each side, every action drops its key, as the toolbar's "Commands" label does. The keys of Linux and Windows, such as `Ctrl+Shift+Alt+C`, need this on a narrow grid.
- Each action of the preview is a pill: its label in dim text and its key in two tones, on the background of a selected entry, with the corner of an entry. A pill has 10 pixels left and right of its text and 4 pixels above and below.
- A diff on the sheet has the sheet's background behind its text, its line numbers and the row at the start of each hunk. Only an added line and a removed line have a background of their own, in green and in red. The diff starts with the row of its first hunk. GPUI Kit's row with the file's name and the counts of added and removed lines is hidden, because the sheet's title row names the file. A diff keeps the sheet's width, and a line wider than the sheet doesn't wrap. The diff scrolls sideways, which Jan accepted on 2026-12-03 for lines longer than about 75 to 79 characters.
- An image sits in the middle of the sheet's body, with the body's padding around it. It is drawn at its own size, scaled down to fit the body's height and the widest body, and a smaller image shows at its own size. The sheet fits the width that the image is drawn at: that width plus the body's padding, never narrower than for a text file and at most 28 pixels from each side of the grid. So a wide image that is also taller than the body scales down to the body's height, and the sheet is as wide as the scaled image, with no space beside it. Jan chose this on 2026-12-03. The sheet's height doesn't change. Ruta takes the image's size from GPUI's decode of the file, the same decode that draws the image, and reads no image file itself. An SVG is drawn at the size it declares. Until the decode finishes, the sheet has its usual width and an empty body. The sheet takes its width in the frame where the image first shows, so the image never shows on a sheet of the wrong width, but the sheet's edges move once when the image is drawn wider than the usual body. A file that GPUI can't decode shows "This image can't be shown." on a sheet of the usual width.
- Rendered Markdown draws its prose in the system's sans-serif, which GPUI names `.SystemUIFont`, at 1.15 times the font size, with lines 1.6 times their size high and 0.9 times the prose's size between paragraphs. On macOS that font is San Francisco. On Windows it is the font of the icon titles, which is Segoe UI on a stock Windows 10 or 11, and Segoe UI when Windows doesn't say. On Linux GPUI asks for IBM Plex Sans, which Ruta doesn't ship, and then takes the first installed family of its own list: Lilex, IBM Plex Sans, Helvetica, Segoe UI, Ubuntu, Adwaita Sans, Cantarell, Noto Sans, DejaVu Sans and Arial. So Ubuntu gets Ubuntu, GNOME 47 and later Adwaita Sans, older GNOME Cantarell, KDE Noto Sans and other systems DejaVu Sans, which is not always the desktop's own font. Lilex is a monospace, so a Linux with Lilex and without IBM Plex Sans draws the prose in it. Jan chose on 2026-12-03 to keep `.SystemUIFont` on every platform, so Ruta names no family of its own on Linux.
- The headings of levels 1, 2 and 3 of Rendered Markdown are 1.8, 1.35 and 1.1 times the size of its prose, in semibold. The headings of levels 4 to 6 have the size of the prose, in medium weight and dim. Code blocks are the font size, and inline code is 0.9 times the size of the prose, on the text color mixed into the sheet's background at 9 %. A link has the accent, and a list's markers are dim. The font size commands scale all of it except the label of a code block's language. The text lies 24 pixels inside each side of the sheet, and its lines wrap there.
- The block elements of Rendered Markdown are boxes with the corner of a box and no line. A table has the text color mixed into the sheet's background at 4.5 %, a head row in dim text and medium weight on a 9 % mix, and 14 pixels left and right of each cell's text and 8 pixels above and below. GPUI Kit draws a table's text at 14/15 of the size of the prose. The frontmatter is a box on the 4.5 % mix with the table cell's padding, its keys in dim text in one column and its values in the next, 18 pixels apart, at 0.92 times the size of the prose. The keys' column is as wide as the longest key, so each value starts at one x. A value too long for its column wraps in it, with no ellipsis, and its key stays level with its first line. Jan chose this on 2026-12-03. A code block has the window's background and 14 pixels left and right of its code. Under its code it keeps GPUI Kit's 14 pixels, as Jan chose on 2026-12-03. GPUI Kit's label names the block's language in its top right corner, in dim text in the one font at a fixed 12 pixels that doesn't follow the font size commands. The block has 28 pixels above its code with a language and 14 without, so a long first line never runs under the label, and a block without a language has no space for one and 14 pixels above and under its code. A quote has a bar 3 pixels wide at its left on a 20 % mix, its text on a 70 % mix, and 14 pixels between the bar and the text. A rule is a bar 40 pixels wide and 3 pixels high on a 16 % mix in the middle of the sheet, with 10 pixels above and below it.
- The checkbox of a task list item in Rendered Markdown is a hollow square with a line of 1 pixel in dim text and a corner of 3 pixels, as a terminal's mark is a hollow dot when the terminal is idle. A done task has a check in the same dim line inside its square, and its text is dim. Neither has the accent. The square is 0.8 times the size of the prose, in whole pixels, and sits in the middle of the item's first line, 8 pixels left of its text. A nested list starts where the text of its item starts. Two items are 0.25 times the size of the prose apart, and the space between two paragraphs when a blank line stands between items.
- Space takes the place of a line under the field of the palette and the file search, and under the preview's row with the file's name.
- Light or dark follows the system setting.

## Updates

ADR 0007 has the reasons for this section.

- Only an **Installed Ruta** looks for an **Update**. The release workflow builds Ruta with a flag that the build reads at compile time, and a build from source, such as `target/release/Ruta.app` or `cargo run`, lacks it. A build from source makes no request, never shows the update pill, and doesn't watch its program file. A release binary unpacked by hand somewhere else has the flag, and its install goes to the platform's default folder.
- The app checks once at launch and then every 24 hours while it runs. The check belongs to the app, not to a window, and Ruta saves nothing about it, so every launch checks again. The GitHub API allows 60 requests an hour from one address without a login.
- The check runs `curl` as a child process with `GET https://api.github.com/repos/janlonden/ruta/releases/latest`. The app keeps GPUI's `NullHttpClient`. GitHub's latest release leaves out drafts and prereleases. Ruta reads the release's tag, such as `v0.4.0`, and compares it part by part with its own version. Only a newer release is an Update. A tag that Ruta can't parse, a failed request or a missing `curl` shows nothing, and Ruta tries again at the next check.
- `check-for-updates = false` in the config file turns the checks off, and Ruta then makes no request at all. A change of the key takes effect when the app reloads the file. Setting it to `false` hides the update pill at once, and setting it back to `true` checks at once.
- While there is an Update, every window's toolbar has the update pill at its right end, after the minimized bar, with the label "Update 0.4.0". The palette lists "Install Ruta 0.4.0" and "Open release notes for 0.4.0", and the About dialog says "Ruta 0.4.0 is available." "Open release notes" opens the release's page on GitHub in the browser. There is no command that checks on request and no way to skip a release. The pill stays until the update is installed or the key turns the checks off.
- A click on the update pill or "Install Ruta 0.4.0" opens a new terminal that splits the focused terminal, as "Open the config file" does, with the title "Update Ruta". Ruta types the install command of the README into the terminal's shell, followed by Enter, so the command shows in the terminal and in the shell's history, and the terminal stays open after it ends. On macOS and Linux the shell is the user's shell, and the command is `curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh`. On Windows the terminal runs PowerShell, pwsh or else powershell, whatever the `shell` key names, because `cmd` and Git Bash can't run `irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex`. The command installs the latest release when it runs, which may be newer than the one the pill named. While the terminal "Update Ruta" exists, a click on the pill focuses it instead of opening another one.
- From launch on, an Installed Ruta compares the modification time and size of its program file every 2 seconds with the ones it started with. On macOS the program file is `Ruta.app/Contents/MacOS/ruta`, which `install.sh` replaces with the whole bundle. Once the file differs, however the install ran, the update pill reads "Restart Ruta" and the palette lists "Restart Ruta". Restart Ruta asks the same confirmation as quitting, when a command is running, then starts the new program and quits. The launch restores the saved windows with new shells.
- On Windows, `install.ps1` renames the running `ruta.exe` to `ruta.exe.old` before it puts the new file in place, because Windows allows renaming a running program but not writing over it. A launch deletes `ruta.exe.old` when it exists.
- The pure core `src/update.rs` reads the release's JSON and compares versions. The edge runs `curl` and reads the program file's size and time. The window tests set the Update and the changed program file directly and make no request. The first full test of the feature is the release after the one that adds it.

## Platforms and distribution

- macOS, Linux and Windows 11 are the supported targets. Windows 10 may work and is untested.
- On Windows every path that Ruta shows or copies has `\` between its folders: in the changes list, the file search, a copied path and a message of the preview. Git for Windows writes `/`, and Ruta turns it into `\` when it reads git's output. The toolbar writes the home folder as `~\`.
- On Windows the window tests don't run. They type into `/bin/sh`, and the screenshot tests among them need a headless renderer and a public text system, which GPUI on Windows lacks. The gate there runs the other tests.
- Each GitHub Release has a prebuilt `Ruta.app` for Apple Silicon Macs and a binary for x86_64 Linux. `install.sh` installs the latest one, and running it again updates Ruta, which an Installed Ruta offers to do (see "Updates"). There is no signing beyond the ad-hoc signature. `docs/adr/0004-releases-with-an-install-script.md` has the reasons, and `docs/releasing.md` the steps.
- Each release also has `ruta.exe` for x86_64 Windows, unsigned. `install.ps1` puts it in `%LOCALAPPDATA%\Programs\Ruta`, adds a Start menu shortcut that carries the app's ID, and leaves PATH alone. Running it again updates Ruta, also while Ruta runs (see "Updates"). `docs/adr/0006-a-windows-release-with-a-powershell-install-script.md` has the reasons.
- Windows on Arm runs the x86_64 build through emulation, and `install.ps1` installs it there. Other machines build Ruta from source with `cargo`.
- On macOS, `macos/bundle.sh` wraps the release build in `Ruta.app` and signs it ad hoc (`codesign -s -`), which needs no certificate. The bundle exists because macOS posts notifications only for a bundle. Its icon is `macos/icon.svg`, white lines on a dark plate in the window color of dark mode, and the Dock shows it in light and in dark mode. Started with `cargo run`, the app has the system's default icon. Linux needs no bundle and has no icon. On Windows, `build.rs` embeds `windows/icon.ico` and the version in `ruta.exe`.

## Stack

`docs/adr/0002-gpui-with-a-terminal-view-written-for-ruta.md` has the reasons.

- GPUI through `gpui-pre`, pinned to the exact version that GPUI Kit pins
- GPUI Kit for the read-only editor with highlighting and the diff view
- Plain GPUI for the tree and the palette. Kit's tree keeps its own selection and keys, and the sidebar needs one selection for the tree and the changes, held in a module without GPUI. Kit's palette dispatches a command from its own search field, so commands that the terminal view handles, such as copy and paste, would never run.
- `alacritty_terminal` for terminal state, scrollback, selection and the PTY
- A terminal view written for Ruta
- The `git` binary for status and diffs
- `notify` for file watching

## Left out of version 1

- Agent features. A Claude Code session is a terminal like any other.
- Workspaces and tabs
- A daemon that keeps processes alive after quitting
- Staging, committing and editing
- Ligatures, inline images
- Exit status on the ended mark
- Notification sequences (OSC 9, 777 and 99), and the message text they carry
- A notification when a command ends in a terminal that isn't focused
- Automatic redistribution when a terminal opens or closes
- Middle-click paste of the primary selection
- Settings for the cursor shape and blink, environment variables, a startup command and the scrollback size
- Reopening a closed terminal
- Search inside file contents, and a side-by-side diff
- Resizing the sidebar by dragging its edge
- A settings window and a first-run welcome screen
- Opening a new terminal or window in a chosen folder
- A theme picker, and forcing light or dark
- A right-click menu in a terminal's text, and the first click on a terminal that isn't focused reaching the program
- Typing in the sidebar that filters the entries
- A font size per terminal or per window
- Shells and scrollback that a launch brings back
