# Ruta

A desktop app that arranges terminals on a grid and shows the files and git changes of the focused terminal's folder. "Ruta" is Swedish for a square or a pane.

## Language

**Terminal**:
One shell session together with the rectangle it occupies in the grid. Terminals never overlap, and they grow into empty cells.
_Avoid_: Pane, tile, tab, window

**Grid**:
The fixed number of columns and rows that divides the area where terminals are shown.
_Avoid_: Canvas, layout

**Cell**:
One unit of the grid. Every edge of a terminal lies on a cell boundary.
_Avoid_: Slot, square

**Character cell**:
The space that one character takes in a terminal, as opposed to a **Cell** of the grid. Only names that mirror alacritty keep its word "cell" for it: alacritty's `Cell` type and a value of it named `cell`, and the PTY's `cell_width` and `cell_height`, which mirror the fields of alacritty's `WindowSize`. Other identifiers and comments say "character cell".
_Avoid_: Cell, when it means this

**Joining character**:
A character made to meet its neighbours on every side of a **Character cell**: a block element, a box-drawing line, corner or arc, or a Powerline separator. Braille is not one, because its dots never touch a neighbour.
_Avoid_: Box character, special glyph, sprite

**Placement**:
An image that a program shows in a rectangle of **Character cells** of a terminal, through Kitty's graphics protocol, sixel or iTerm2's inline files. One image can have several placements.
_Avoid_: Sprite, inline image

**Font size**:
The one size, in pixels, that draws all text in every window. It is the size in the config file plus a saved change that the font size commands make.
_Avoid_: Zoom, text size, scale

**Theme**:
The colors of one appearance, light or dark, under a name: the window, the backgrounds of the terminals and of the boxes over the window, the text, the dim text, the accent, the cursor and the 16 colors. A name can have a theme for light, one for dark, or both, as Catppuccin has Latte and Mocha. The config file names one theme for light and one for dark. Ruta ships its own theme "Ruta" and seven others, and the user adds theme files. The code's `Theme` is one appearance's colors, and a `ThemeFile` holds the themes of one name. While "Choose theme" is open, every window shows the selected theme on trial in place of the config file's.
_Avoid_: Color scheme, palette, preview (for a theme on trial)

**Theme on trial**:
The **Theme** that every window shows in place of the config file's: the one selected in "Choose theme" until that box closes or its window goes away, then the one that Enter kept until the config file is read or its write fails. The window whose "Choose theme" selected it owns it, so a close of "Choose theme" in another window leaves it. The code's `ThemeTrial` is one.
_Avoid_: Preview, preview theme, trial theme

**Minimized terminal**:
A terminal that is taken out of the grid while its process keeps running.
_Avoid_: Parked terminal, hidden terminal, background terminal

**Closed terminal**:
What a window keeps of a terminal that the close command ended, for "Reopen closed terminal": its rectangle, its rename, its folder, its scrollback and screen, and the id of the Claude Code session that ran in it. A window keeps its last 10, in memory only.
_Avoid_: Recently closed, trash

**Running terminal**:
A terminal whose shell has a command in the foreground. On Windows, a terminal whose shell has a child process.
_Avoid_: Busy terminal, active terminal

**Idle terminal**:
A terminal whose shell waits at its prompt.
_Avoid_: Inactive terminal

**Process probe**:
What Ruta asks the system about a batch of shells: the command in each one's foreground with its process and program file, and its folder. On macOS and Linux it asks each shell's terminal for its foreground process group. On Windows one snapshot of the system's processes answers for all the shells, a shell's command is its newest child, and its folder is the one it reported last or started in. The code's `process_probe::probe` is one.
_Avoid_: Process scan, process watcher, process monitor

**Status poll**:
What each window does every half second, unless the last round found every terminal's shell waiting at its prompt and no input or output arrived since the round before it: it asks the **Process probe** about its terminals' shells and reads the session file of each Claude Code it finds. One round turns the answers into the **Titles** and marks that changed, the Claude Code sessions the **Shell host** must hear of, a save after a terminal's folder changed, whether Claude Code started, the folder that the **Sidebar** follows, and the terminals whose shell waits at its prompt in the folder it reported, for which the window asks the system for no folder until the next round. The code's `StatusPoll::take_round` takes one round.
_Avoid_: Status tick, refresh, heartbeat

**Shell host**:
The `ruta` process that owns the shells and keeps a parsed terminal of each one. A window opens, resizes and ends its shells through it, and gets the state of each shell's terminal when it connects.
_Avoid_: Daemon, server, mux, backend

**Terminal file**:
The file in which the **Shell host** keeps a terminal's scrollback and screen, and the id of the Claude Code session that runs in it, on disk, so that a launch after a logout or a reboot can show the text again and resume the session.
_Avoid_: Snapshot, dump, restore file

**Restored text**:
What a terminal shows above its new shell after a logout or a reboot: the saved text of its **Terminal file** with its colors, then a dim line "Restored from" with the date and time of the save.
_Avoid_: Old output, history, snapshot

**Shell integration**:
What Ruta adds to a shell's start so that the shell tells Ruta its folder and the exit status of each command.
_Avoid_: Prompt hook, OSC 7, folder report

**Shell start**:
What a new shell starts with: its program and arguments, the `[env]` table, its folder, its size, the lines of scrollback, its **Restored text** and whether it gets **Shell integration**. The window builds it from the config file and the **Terminal file**, and the **Shell host** starts the shell from it. The code's `ShellStart` is one.
_Avoid_: Spawn options, open request, launch config

**Output reader**:
The one pass over each read of a shell's output that parses it into a terminal state and its images and finds the sequences that alacritty's parser ignores: the folder reports, the OSC 133 marks and the notification sequences. The window and the **Shell host** each read a shell's output in their own role. The shell host reads what must survive a reconnect, and the window reads what only the live view needs. The code's `OutputReader` is one.
_Avoid_: Scanner, parser, feed (for the whole pass)

**Output state**:
What a window has made of a shell's output so far: alacritty's terminal state with its screen, scrollback and modes, the images, what the OSC 133 marks reported last, and on Windows the folder that the shell reported last. The **Output reader** writes it in the window's role, and the view of the **Terminal** draws it. The **Shell host** keeps a parsed terminal of the same shell for the next window. The code's `OutputState` is one.
_Avoid_: Window terminal, the window's terminal, feed

**Title**:
The name a **Terminal** shows on its title row: its rename, else the command of the **Ended mark**, else the title its program set, else the command in the foreground, else the shell's name. The window takes the **Focused terminal**'s title.
_Avoid_: Label, caption, tab name

**Ended mark**:
The mark on a **Terminal** whose command ended while it wasn't the **Focused terminal** of the active window. It is red when the command failed.
_Avoid_: Exited state, dead terminal

**Attention mark**:
The mark on a **Terminal** whose program asked for attention, until the terminal is the **Focused terminal** of the active window.
_Avoid_: Alert, bell, badge, urgent, notification

**Toolbar**:
The row at the top of the window with the sidebar button, the **Palette field**, and the **Notifications button** and the **Update button** while they show. On Windows it ends in the minimize, maximize and close buttons that Ruta draws.
_Avoid_: Title bar, header, tab bar

**Palette field**:
The field in the middle of the **Toolbar**, on the middle of the window, as wide as what it shows while there is room. It shows the **Focused terminal**'s folder and branch and the key of the **Command palette**, and a click on it opens the **Command palette**.
_Avoid_: Omni field, search bar, address bar

**Shelf**:
The row under the **Grid** that holds one entry per minimized terminal, as many as fit, and counts the rest. It shows only while a terminal is minimized.
_Avoid_: Minimized bar, dock, tray, taskbar

**Distribute evenly**:
Giving the terminals equal widths and heights while each one stays where it is.
_Avoid_: Equalize, balance, tidy

**Focused terminal**:
The terminal that receives the keyboard. The sidebar follows its folder.
_Avoid_: Selected terminal, active terminal

**Zoomed terminal**:
The **Focused terminal** while the window draws it over the whole **Grid**. The other terminals keep their rectangles and aren't drawn. The window's own Zoom button is a different thing.
_Avoid_: Maximized terminal, full screen terminal, solo

**Arrangement**:
The **Terminals** of one window: their rectangles on the **Grid**, the **Minimized terminals**, which one is the **Focused terminal**, whether it is the **Zoomed terminal**, and each one's **Title**, **Ended mark** and **Attention mark**. A launch restores the saved arrangement of each window with the renames and the shells that still run in the **Shell host**, and without the zoom. After a logout or a reboot each terminal gets a new shell below its **Restored text**. The saved file holds no marks. A bell or a notification sequence in output that no window received sets the **Attention mark** when a window shows the terminal again.
_Avoid_: Layout, workspace

**Command palette**:
The list under the **Toolbar**, on the middle of the window, opened from the **Palette field**, that finds a **Terminal**, a command or a setting by part of its name in one of its **Scopes**. It gives the terminal the keyboard, restoring a **Minimized terminal**, runs the command, or changes the setting in its row and writes it into the config file.
_Avoid_: Launcher, command menu

**Scope**:
Which entries the **Command palette** shows: All, Terminals, Commands, Files (the **File search**), In files (the **Search in files**) or Settings. All shows each kind under a heading, the files and the settings only for a query. Tab and Shift+Tab move between the scopes, and the query stays. Themes, the list of "Choose theme", shows in the same box, and only "Choose theme" or a theme's row of Settings opens it. Its row under the field holds the switch of "Light" and "Dark" in place of the scopes, and Tab switches those lists.
_Avoid_: Tab, filter, mode

**File search**:
The **Scope** Files of the **Command palette**, which finds a file of the **Focused terminal**'s file tree by letters of its path, and opens it in the **Preview**. All shows its best five matches for a query.
_Avoid_: Quick open, fuzzy finder, go to file

**Search in files**:
The **Scope** In files of the **Command palette**, which finds the lines with a plain-text query in the files of the **Focused terminal**'s file tree, grouped by file, and opens the file of a line in the **Preview** at that line.
_Avoid_: Grep, find in files, global search

**Box over the window**:
One of nine things the window draws over the **Grid**, and over the **Sidebar** where it reaches it. The ones that aren't drawn at the pointer or on a **Terminal** sit on the window's middle. On every platform these are the **Command palette**, the **Context menu**, the field that renames a **Terminal**, the **Welcome**, "Choose theme" and the problems with the config file. Only Linux draws the other three there: the confirmation before a running command or a terminal ends, the question whether to turn on Claude Code's notifications in Ruta, and the "About Ruta" dialog. The first five have the keyboard while they are open. Opening one of those five closes the one that was open. Closing one gives the keyboard back to where it was when the first of them opened: a **Terminal**, the **Sidebar** or the **Preview**.
_Avoid_: Popup, modal, overlay

**Sidebar**:
The area on the left of the window, under the **Toolbar**, that shows either the file tree or the changes list of the focused terminal's folder, with a switch of the two at its top.
_Avoid_: Files bar, panel, explorer

**File tree**:
The folders and files under the root of the git repo or worktree, or under the folder itself outside a repo.
_Avoid_: Explorer, file browser

**Changes list**:
The staged, unstaged and untracked files, with their added and removed line counts.
_Avoid_: Git panel, status

**Search row**:
The row with a field that finds text, a note with the current match's place and the number of matches or that nothing matches, and a "close" label. A **Terminal**'s sits at its bottom, finds text in its scrollback and screen, and belongs to that one terminal. The **Preview**'s sits under its header and finds text in the file it shows. Neither is a **Box over the window**.
_Avoid_: Find bar, search bar, search box, overlay

**Preview**:
The view that shows a file or a diff from the **Sidebar**, a file from the **File search** or the **Search in files**, or a file whose path a **Terminal**'s text shows. It shows in one of two places: over the window, a sheet on the window's middle under the **Toolbar**, with the **Sidebar** and the terminals drawn behind a veil, or beside the grid, a panel at the window's right that the **Grid** gives way to. Its header shows the file's name and folder and the close button, and a footer under its body holds its other actions. It is not a **Box over the window**.
_Avoid_: Viewer, popup

**Welcome**:
The **Box over the window** in the shape of the **Command palette**, that the first launch shows once: the things that matter most, each with its key from the config file, then "Turn on Claude Code's notifications in Ruta" while the palette offers it, "Open settings" and "Close". "Show welcome" in the palette shows it again. It is a **Box over the window**, so Esc closes it and gives the keyboard back.
_Avoid_: Onboarding, first-run screen, tour, splash

**Rendered Markdown**:
A Markdown file in the **Preview** drawn with its headings, lists, links and images instead of its source text. A diff of a Markdown file is never rendered.
_Avoid_: Markdown preview, formatted view, reader mode

**Context menu**:
The list that opens at the pointer on a right-click of a **Terminal**'s title or text, of a minimized terminal on the **Shelf**, or of a **Sidebar** entry, and offers the actions for that target.
_Avoid_: Popup, dropdown, right-click menu

**Menu bar**:
The system's menu at the top of the screen on macOS, which lists the app's commands with their keys. Linux and Windows have none.
_Avoid_: Toolbar, app menu

**Release**:
A version of Ruta published on GitHub, which the install command installs.
_Avoid_: Build, version (on its own)

**Update**:
A **Release** newer than the version of the running Ruta.
_Avoid_: Upgrade, new version

**Installed Ruta**:
The copy of Ruta that the install command put in place. A build from source is not one, and only an installed Ruta looks for an **Update**.
_Avoid_: Release build, app (on its own)

**Update button**:
The tinted button at the right end of the **Toolbar** that offers an **Update**, and "Restart Ruta" once an install changed the program file of the running Ruta, with or without an **Update**. Only an **Installed Ruta** shows it, and `check-for-updates = false` hides it.
_Avoid_: Update pill, update mark, badge

**Notifications button**:
The button left of the **Update button** that offers to turn on Claude Code's notifications in Ruta, which adds a Notification hook to Claude Code's settings. It shows the **Attention mark**'s dot and has its label in a tooltip. It shows once a **Terminal** has run Claude Code while the key `preferredNotifChannel` in Claude Code's settings is missing or `auto` and the hook isn't there. "Not now" hides it for good, and so does a "Not now" to the bell pill of Ruta 0.5.0.
_Avoid_: Notifications pill, bell pill, Claude pill, Claude Code pill
