//! Every command of the app, with the name that the config file binds a key to, the label that
//! the command palette shows, and the default keys. This module is in the pure core.

use crate::grid::Direction;
use crate::sidebar::SidebarState;

/// A command that a key, the palette, a menu or a click runs.
// `CommandPalette` is the glossary's name for the command palette.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Command {
    CommandPalette,
    NewTerminal,
    /// Asks for a folder with the system's dialog, and splits the focused terminal as
    /// `NewTerminal` does, with the new terminal in that folder.
    NewTerminalInFolder,
    SplitSideBySide,
    SplitOneAboveTheOther,
    CloseTerminal,
    /// Brings back the terminal that the close command ended last in the window.
    ReopenClosedTerminal,
    Focus(Direction),
    /// Swaps the focused terminal with its neighbour.
    Swap(Direction),
    /// Moves the focused terminal's right edge one cell to the left, or its left edge when
    /// the right edge is the border of the grid, and the same for the other directions.
    Resize(Direction),
    DistributeEvenly,
    /// Makes the font size of every window 1 pixel larger.
    IncreaseFontSize,
    /// Makes the font size of every window 1 pixel smaller.
    DecreaseFontSize,
    /// Clears the change that the two commands above made.
    ResetFontSize,
    /// Writes `theme-mode` in the config file to force the opposite of the appearance that
    /// shows.
    SwitchLightAndDark,
    /// Writes `theme-mode` in the config file to show the system's appearance again.
    FollowSystemAppearance,
    ToggleFullScreen,
    /// Opens the command palette on the scope Settings.
    Settings,
    /// Opens "Choose theme" in the command palette's box, which shows each theme as it is
    /// selected.
    ChooseTheme,
    /// Opens the config file with the editor command in a new terminal.
    OpenConfig,
    MinimizeTerminal,
    /// Draws the focused terminal over the whole grid, or ends that.
    ZoomTerminal,
    /// Restores the terminal at a position on the Shelf, counted from 0. Only the
    /// positions below `RESTORE_POSITIONS` have a command.
    RestoreMinimized(usize),
    RenameTerminal,
    Copy,
    Paste,
    /// Selects every line of the scrollback and the screen.
    SelectAll,
    /// Opens the search row of the focused terminal, which finds text in its scrollback and
    /// screen.
    Find,
    /// Drops the scrollback and the lines above the cursor's line.
    ClearScrollback,
    /// Scrolls the scrollback up by the lines of the screen.
    ScrollPageUp,
    /// Scrolls the scrollback down by the lines of the screen.
    ScrollPageDown,
    /// Scrolls to the first line of the scrollback.
    ScrollToTop,
    /// Scrolls back to the screen.
    ScrollToBottom,
    NewWindow,
    ToggleSidebar,
    ShowFileTree,
    ShowChangesList,
    ShowIgnoredFiles,
    /// Closes every folder of the file tree.
    CloseAllFolders,
    /// Opens the command palette on Files.
    FindFile,
    /// Opens the command palette on In files.
    SearchInFiles,
    CopyPath,
    OpenInEditor,
    /// Splits the focused terminal as `NewTerminal` does, with the new terminal in the folder
    /// of the file in the preview, or in the selected sidebar entry's folder.
    NewTerminalHere,
    /// Selects the file in the preview, or the selected sidebar entry, in the file manager.
    ShowInFileManager,
    /// Opens the file in the preview, or the selected sidebar entry, with the system's
    /// default app for it.
    OpenWithDefaultApp,
    /// Shows the app's name and version in a dialog.
    About,
    /// Shows the welcome box over the window again.
    ShowWelcome,
    /// Shows the keys bar over the bottom of the grid until the next key or click.
    ShowKeys,
    /// Moves the preview beside the grid, where every preview opens from then on.
    ShowPreviewBeside,
    /// Moves the preview over the window, where every preview opens from then on.
    ShowPreviewOver,
    /// Quits and leaves the shells running in the shell host.
    Quit,
    /// Ends every shell of the shell host and quits.
    EndAllAndQuit,
    PaletteSelectNext,
    PaletteSelectPrevious,
    /// Runs the selected entry of the palette.
    PaletteRun,
    PaletteDismiss,
    /// Shows the list of the other appearance in "Choose theme".
    PaletteOtherAppearance,
    /// Shows the next scope of the command palette.
    PaletteNextScope,
    /// Shows the scope before in the command palette.
    PalettePreviousScope,
    SidebarSelectNext,
    SidebarSelectPrevious,
    /// Opens the selected folder, or moves into it.
    SidebarOpenFolder,
    /// Closes the selected folder, or moves to the folder above.
    SidebarCloseFolder,
    /// Opens the preview or the diff of the selected entry.
    SidebarOpenEntry,
    /// Gives the keyboard back to the focused terminal.
    SidebarLeave,
    ClosePreview,
    /// Switches a Markdown file in the preview between rendered and source.
    ToggleMarkdownSource,
    /// Switches a diff in the preview between side by side and unified.
    ToggleSideBySideDiff,
}

/// Whether the window shows what the commands on a path act on: the sidebar's selected entry
/// while the sidebar shows, or the file in the preview (`docs/design.md`, Command palette).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathInView {
    Shown,
    Hidden,
}

impl PathInView {
    /// What the window shows with `sidebar` and a preview open or not.
    pub(crate) fn of(sidebar: SidebarState, preview_open: bool) -> PathInView {
        if sidebar.shown || preview_open {
            PathInView::Shown
        } else {
            PathInView::Hidden
        }
    }
}

/// Where a command's key works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Anywhere in the app, also with no window open.
    App,
    /// Anywhere in a window.
    Window,
    /// In the focused terminal.
    Terminal,
    /// In the sidebar, and in the preview over the window.
    Sidebar,
    /// In the command palette and the context menu.
    Palette,
    /// In the preview, which is inside `Sidebar`.
    Preview,
}

impl Scope {
    /// Whether a key could mean a command of each scope at once. The terminals, the sidebar
    /// and the palette never have the keyboard together. The preview is inside the sidebar's
    /// key context, and its Escape hides the Escape of the sidebar on purpose.
    pub(crate) fn overlaps(self, other: Scope) -> bool {
        let everywhere = |scope| matches!(scope, Scope::App | Scope::Window);
        self == other || everywhere(self) || everywhere(other)
    }
}

/// The platforms with their own default keys and their own way of writing a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    MacOs,
    Linux,
    /// Windows, which has the Linux keys except where they use Super, or Ctrl+Alt with a key
    /// that types a character.
    Windows,
}

impl Platform {
    /// The platform the app runs on. Every platform but macOS and Windows gets the Linux keys.
    pub(crate) fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// The character that the platform writes between the folders of a path.
    pub(crate) fn separator(self) -> char {
        match self {
            Platform::MacOs | Platform::Linux => '/',
            Platform::Windows => '\\',
        }
    }

    /// The byte of the Enter key that ends a line typed into a shell. Windows gets `\r`,
    /// because `ConPTY` may read a line feed as another key.
    pub(crate) fn enter(self) -> char {
        match self {
            Platform::MacOs | Platform::Linux => '\n',
            Platform::Windows => '\r',
        }
    }

    /// Whether `character` separates the folders of a path. Windows reads `/` as `\` too.
    pub(crate) fn is_separator(self, character: char) -> bool {
        character == '/' || character == self.separator()
    }
}

/// A command's name in the config file, its label in the palette and its default keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Description {
    name: &'static str,
    label: &'static str,
    macos: &'static str,
    linux: &'static str,
    /// The Windows key where it isn't the Linux key.
    windows: Option<&'static str>,
}

impl Description {
    /// A command whose Windows key is its Linux key.
    const fn new(
        name: &'static str,
        label: &'static str,
        macos: &'static str,
        linux: &'static str,
    ) -> Description {
        Description {
            name,
            label,
            macos,
            linux,
            windows: None,
        }
    }

    /// The command with `keys` on Windows in place of its Linux key.
    const fn on_windows(self, keys: &'static str) -> Description {
        Description {
            windows: Some(keys),
            ..self
        }
    }
}

/// How many positions on the Shelf have a command that restores the terminal there.
const RESTORE_POSITIONS: usize = 9;

/// The descriptions of restoring each position on the Shelf. GPUI on Linux turns
/// Ctrl+Shift+1 into `ctrl-!`, which `ctrl-shift-1` never matches, so restoring uses Ctrl+Alt
/// there. Windows uses Alt alone, because `AltGr` arrives as Ctrl+Alt there.
#[rustfmt::skip]
const RESTORE: [Description; RESTORE_POSITIONS] = [
    Description::new("restore-minimized-1", "Restore minimized terminal 1", "cmd-1", "ctrl-alt-1").on_windows("alt-1"),
    Description::new("restore-minimized-2", "Restore minimized terminal 2", "cmd-2", "ctrl-alt-2").on_windows("alt-2"),
    Description::new("restore-minimized-3", "Restore minimized terminal 3", "cmd-3", "ctrl-alt-3").on_windows("alt-3"),
    Description::new("restore-minimized-4", "Restore minimized terminal 4", "cmd-4", "ctrl-alt-4").on_windows("alt-4"),
    Description::new("restore-minimized-5", "Restore minimized terminal 5", "cmd-5", "ctrl-alt-5").on_windows("alt-5"),
    Description::new("restore-minimized-6", "Restore minimized terminal 6", "cmd-6", "ctrl-alt-6").on_windows("alt-6"),
    Description::new("restore-minimized-7", "Restore minimized terminal 7", "cmd-7", "ctrl-alt-7").on_windows("alt-7"),
    Description::new("restore-minimized-8", "Restore minimized terminal 8", "cmd-8", "ctrl-alt-8").on_windows("alt-8"),
    Description::new("restore-minimized-9", "Restore minimized terminal 9", "cmd-9", "ctrl-alt-9").on_windows("alt-9"),
];

/// The description of restoring a position from `RESTORE_POSITIONS` on. The window menu and
/// the palette list every minimized terminal, but only the first positions have a command, so
/// the others have no name, label or key.
const NO_RESTORE: Description = Description::new("", "", "", "");

impl Command {
    /// Every command, once each.
    pub(crate) const ALL: [Command; 86] = [
        Command::CommandPalette,
        Command::NewTerminal,
        Command::NewTerminalInFolder,
        Command::SplitSideBySide,
        Command::SplitOneAboveTheOther,
        Command::CloseTerminal,
        Command::ReopenClosedTerminal,
        Command::Focus(Direction::Left),
        Command::Focus(Direction::Down),
        Command::Focus(Direction::Up),
        Command::Focus(Direction::Right),
        Command::Swap(Direction::Left),
        Command::Swap(Direction::Down),
        Command::Swap(Direction::Up),
        Command::Swap(Direction::Right),
        Command::Resize(Direction::Left),
        Command::Resize(Direction::Down),
        Command::Resize(Direction::Up),
        Command::Resize(Direction::Right),
        Command::DistributeEvenly,
        Command::IncreaseFontSize,
        Command::DecreaseFontSize,
        Command::ResetFontSize,
        Command::SwitchLightAndDark,
        Command::FollowSystemAppearance,
        Command::ToggleFullScreen,
        Command::Settings,
        Command::ChooseTheme,
        Command::OpenConfig,
        Command::MinimizeTerminal,
        Command::ZoomTerminal,
        Command::RestoreMinimized(0),
        Command::RestoreMinimized(1),
        Command::RestoreMinimized(2),
        Command::RestoreMinimized(3),
        Command::RestoreMinimized(4),
        Command::RestoreMinimized(5),
        Command::RestoreMinimized(6),
        Command::RestoreMinimized(7),
        Command::RestoreMinimized(8),
        Command::RenameTerminal,
        Command::Copy,
        Command::Paste,
        Command::SelectAll,
        Command::Find,
        Command::ClearScrollback,
        Command::ScrollPageUp,
        Command::ScrollPageDown,
        Command::ScrollToTop,
        Command::ScrollToBottom,
        Command::NewWindow,
        Command::ToggleSidebar,
        Command::ShowFileTree,
        Command::ShowChangesList,
        Command::ShowIgnoredFiles,
        Command::CloseAllFolders,
        Command::FindFile,
        Command::SearchInFiles,
        Command::CopyPath,
        Command::OpenInEditor,
        Command::NewTerminalHere,
        Command::ShowInFileManager,
        Command::OpenWithDefaultApp,
        Command::About,
        Command::ShowWelcome,
        Command::ShowKeys,
        Command::ShowPreviewBeside,
        Command::ShowPreviewOver,
        Command::Quit,
        Command::EndAllAndQuit,
        Command::PaletteSelectNext,
        Command::PaletteSelectPrevious,
        Command::PaletteRun,
        Command::PaletteDismiss,
        Command::PaletteOtherAppearance,
        Command::PaletteNextScope,
        Command::PalettePreviousScope,
        Command::SidebarSelectNext,
        Command::SidebarSelectPrevious,
        Command::SidebarOpenFolder,
        Command::SidebarCloseFolder,
        Command::SidebarOpenEntry,
        Command::SidebarLeave,
        Command::ClosePreview,
        Command::ToggleMarkdownSource,
        Command::ToggleSideBySideDiff,
    ];

    /// The command that the config file names `name`.
    pub(crate) fn from_name(name: &str) -> Option<Command> {
        Command::ALL
            .into_iter()
            .find(|command| command.name() == name)
    }

    /// The name in the `[keys]` table of the config file.
    pub(crate) fn name(self) -> &'static str {
        self.describe().name
    }

    /// The text in the command palette.
    pub(crate) fn label(self) -> &'static str {
        self.describe().label
    }

    /// The default key, or an empty string for a command without one.
    pub(crate) fn default_keys(self, platform: Platform) -> &'static str {
        let description = self.describe();
        match platform {
            Platform::MacOs => description.macos,
            Platform::Linux => description.linux,
            Platform::Windows => description.windows.unwrap_or(description.linux),
        }
    }

    /// Whether the command palette lists the command. It leaves out itself and the commands
    /// that restore a position on the Shelf, because the entry of the terminal at that
    /// position runs the same and shows its key. It leaves out the commands that work only
    /// inside the palette, the sidebar or the preview. The palette closes before an entry runs,
    /// and the entry runs from where the keyboard returns, so these would do nothing unless the
    /// palette opened from that place, where their keys already work. It leaves out "New
    /// terminal here", which the context menu of a sidebar entry offers (`docs/design.md`,
    /// Mouse). It lists the commands on a path only while `path` shows what they act on, so
    /// that an entry never acts on a path that no part of the window shows.
    pub(crate) fn in_palette(self, path: PathInView) -> bool {
        let acts_on_path = matches!(
            self,
            Command::CopyPath
                | Command::OpenInEditor
                | Command::ShowInFileManager
                | Command::OpenWithDefaultApp
        );
        let left_out = matches!(
            self,
            Command::CommandPalette
                | Command::RestoreMinimized(_)
                | Command::NewTerminalHere
                | Command::PaletteSelectNext
                | Command::PaletteSelectPrevious
                | Command::PaletteRun
                | Command::PaletteDismiss
                | Command::PaletteOtherAppearance
                | Command::PaletteNextScope
                | Command::PalettePreviousScope
                | Command::SidebarSelectNext
                | Command::SidebarSelectPrevious
                | Command::SidebarOpenFolder
                | Command::SidebarCloseFolder
                | Command::SidebarOpenEntry
                | Command::SidebarLeave
                | Command::ClosePreview
                | Command::ToggleMarkdownSource
                | Command::ToggleSideBySideDiff
        );
        !left_out && (path == PathInView::Shown || !acts_on_path)
    }

    /// Where the command's key works.
    pub(crate) fn scope(self) -> Scope {
        match self {
            Command::Copy
            | Command::Paste
            | Command::SelectAll
            | Command::Find
            | Command::ClearScrollback
            | Command::ScrollPageUp
            | Command::ScrollPageDown
            | Command::ScrollToTop
            | Command::ScrollToBottom => Scope::Terminal,
            Command::Quit | Command::EndAllAndQuit | Command::NewWindow => Scope::App,
            Command::CopyPath
            | Command::OpenInEditor
            | Command::NewTerminalHere
            | Command::ShowInFileManager
            | Command::OpenWithDefaultApp
            | Command::SidebarSelectNext
            | Command::SidebarSelectPrevious
            | Command::SidebarOpenFolder
            | Command::SidebarCloseFolder
            | Command::SidebarOpenEntry
            | Command::SidebarLeave => Scope::Sidebar,
            Command::PaletteSelectNext
            | Command::PaletteSelectPrevious
            | Command::PaletteRun
            | Command::PaletteDismiss
            | Command::PaletteOtherAppearance
            | Command::PaletteNextScope
            | Command::PalettePreviousScope => Scope::Palette,
            Command::ClosePreview
            | Command::ToggleMarkdownSource
            | Command::ToggleSideBySideDiff => Scope::Preview,
            Command::CommandPalette
            | Command::NewTerminal
            | Command::NewTerminalInFolder
            | Command::SplitSideBySide
            | Command::SplitOneAboveTheOther
            | Command::CloseTerminal
            | Command::ReopenClosedTerminal
            | Command::Focus(_)
            | Command::Swap(_)
            | Command::Resize(_)
            | Command::DistributeEvenly
            | Command::IncreaseFontSize
            | Command::DecreaseFontSize
            | Command::ResetFontSize
            | Command::SwitchLightAndDark
            | Command::FollowSystemAppearance
            | Command::ToggleFullScreen
            | Command::Settings
            | Command::ChooseTheme
            | Command::OpenConfig
            | Command::MinimizeTerminal
            | Command::ZoomTerminal
            | Command::RestoreMinimized(_)
            | Command::RenameTerminal
            | Command::ToggleSidebar
            | Command::ShowFileTree
            | Command::ShowChangesList
            | Command::ShowIgnoredFiles
            | Command::CloseAllFolders
            | Command::FindFile
            | Command::SearchInFiles
            | Command::About
            | Command::ShowWelcome
            | Command::ShowKeys
            | Command::ShowPreviewBeside
            | Command::ShowPreviewOver => Scope::Window,
        }
    }

    /// Whether a key that both commands have could run only one of them. Commands whose
    /// scopes don't overlap never collide. Neither do the command that changes the palette's
    /// scope and the one that switches the list of "Choose theme", because the row of scopes and
    /// that switch never show in one box, and GPUI hands a key that one box doesn't take to the
    /// next binding of the key.
    pub(crate) fn collides_with(self, other: Command) -> bool {
        let tab_in_one_box = |a, b| {
            matches!(
                (a, b),
                (
                    Command::PaletteNextScope | Command::PalettePreviousScope,
                    Command::PaletteOtherAppearance
                )
            )
        };
        self.scope().overlaps(other.scope())
            && !tab_in_one_box(self, other)
            && !tab_in_one_box(other, self)
    }

    /// Whether the window runs the command when its action reaches the window. The sidebar's
    /// commands on a path run in the window too, because they act on the file in the preview
    /// as well, and the palette and the context menu run them.
    pub(crate) fn runs_in_window(self) -> bool {
        match self.scope() {
            Scope::Window => true,
            Scope::Sidebar => matches!(
                self,
                Command::CopyPath
                    | Command::OpenInEditor
                    | Command::NewTerminalHere
                    | Command::ShowInFileManager
                    | Command::OpenWithDefaultApp
            ),
            Scope::App | Scope::Terminal | Scope::Palette | Scope::Preview => false,
        }
    }

    /// The name, the label, and the default keys on macOS, Linux and Windows. Linux uses
    /// Ctrl+Shift where macOS uses Cmd. On Linux and Windows, Alt and an arrow moves the
    /// focus. On Linux and Windows, Shift+Alt and an arrow swaps the focused terminal with its
    /// neighbour. The systems take the arrow keys with more modifiers. GNOME takes
    /// Ctrl+Shift+Alt and an arrow. KDE takes Ctrl+Shift+Super and an arrow. Older Intel
    /// graphics drivers on Windows take Ctrl+Alt and an arrow. Windows has the Linux key unless
    /// `on_windows` names another. `on_windows` names another where the Linux key uses Ctrl+Alt
    /// with a key that types a character, because Windows reports `AltGr` as Ctrl+Alt
    /// (`docs/design.md`, Keyboard).
    fn describe(self) -> Description {
        match self {
            Command::CommandPalette => Description::new(
                "command-palette",
                "Command palette",
                "cmd-shift-p",
                "ctrl-shift-p",
            ),
            Command::NewTerminal => {
                Description::new("new-terminal", "New terminal", "cmd-t", "ctrl-shift-t")
            }
            Command::NewTerminalInFolder => {
                Description::new("new-terminal-in-folder", "New terminal in folder…", "", "")
            }
            Command::SplitSideBySide => Description::new(
                "split-side-by-side",
                "Split side by side",
                "cmd-d",
                "ctrl-shift-d",
            ),
            // On Linux and Windows, ctrl-shift-d splits side by side.
            Command::SplitOneAboveTheOther => Description::new(
                "split-one-above-the-other",
                "Split one above the other",
                "cmd-shift-d",
                "ctrl-shift-s",
            ),
            Command::CloseTerminal => {
                Description::new("close-terminal", "Close terminal", "cmd-w", "ctrl-shift-w")
            }
            // On Linux, ctrl-shift-t opens a new terminal.
            Command::ReopenClosedTerminal => Description::new(
                "reopen-closed-terminal",
                "Reopen closed terminal",
                "cmd-shift-t",
                "ctrl-shift-alt-t",
            )
            .on_windows("ctrl-shift-u"),
            Command::Focus(direction) => match direction {
                Direction::Left => {
                    Description::new("focus-left", "Focus left", "cmd-alt-left", "alt-left")
                }
                Direction::Down => {
                    Description::new("focus-down", "Focus down", "cmd-alt-down", "alt-down")
                }
                Direction::Up => Description::new("focus-up", "Focus up", "cmd-alt-up", "alt-up"),
                Direction::Right => {
                    Description::new("focus-right", "Focus right", "cmd-alt-right", "alt-right")
                }
            },
            Command::Swap(direction) => match direction {
                Direction::Left => Description::new(
                    "swap-left",
                    "Swap with the terminal to the left",
                    "cmd-alt-shift-left",
                    "alt-shift-left",
                ),
                Direction::Down => Description::new(
                    "swap-down",
                    "Swap with the terminal below",
                    "cmd-alt-shift-down",
                    "alt-shift-down",
                ),
                Direction::Up => Description::new(
                    "swap-up",
                    "Swap with the terminal above",
                    "cmd-alt-shift-up",
                    "alt-shift-up",
                ),
                Direction::Right => Description::new(
                    "swap-right",
                    "Swap with the terminal to the right",
                    "cmd-alt-shift-right",
                    "alt-shift-right",
                ),
            },
            Command::Resize(direction) => match direction {
                Direction::Left => Description::new(
                    "resize-left",
                    "Resize left",
                    "cmd-ctrl-left",
                    "ctrl-shift-left",
                ),
                Direction::Down => Description::new(
                    "resize-down",
                    "Resize down",
                    "cmd-ctrl-down",
                    "ctrl-shift-down",
                ),
                Direction::Up => {
                    Description::new("resize-up", "Resize up", "cmd-ctrl-up", "ctrl-shift-up")
                }
                Direction::Right => Description::new(
                    "resize-right",
                    "Resize right",
                    "cmd-ctrl-right",
                    "ctrl-shift-right",
                ),
            },
            Command::DistributeEvenly => Description::new(
                "distribute-evenly",
                "Distribute evenly",
                "cmd-e",
                "ctrl-shift-e",
            ),
            // The Linux keys use Ctrl+Alt, because the config check refuses Shift with a digit
            // there, so Ctrl+Shift+0 would not load.
            Command::IncreaseFontSize => Description::new(
                "increase-font-size",
                "Increase font size",
                "cmd-=",
                "ctrl-alt-=",
            )
            .on_windows("ctrl-="),
            Command::DecreaseFontSize => Description::new(
                "decrease-font-size",
                "Decrease font size",
                "cmd--",
                "ctrl-alt--",
            )
            .on_windows("ctrl--"),
            Command::ResetFontSize => {
                Description::new("reset-font-size", "Reset font size", "cmd-0", "ctrl-alt-0")
                    .on_windows("ctrl-0")
            }
            // The config file can bind a key to them (`docs/design.md`, Look).
            Command::SwitchLightAndDark => {
                Description::new("switch-light-and-dark", "Switch light and dark", "", "")
            }
            Command::FollowSystemAppearance => Description::new(
                "follow-system-appearance",
                "Follow the system's appearance",
                "",
                "",
            ),
            // F11 is the full screen key on Linux, so a program in a terminal there doesn't rely on
            // it.
            Command::ToggleFullScreen => Description::new(
                "toggle-full-screen",
                "Enter or leave full screen",
                "ctrl-cmd-f",
                "f11",
            ),
            // `⌘,` opens the settings of a macOS app. The Linux key uses Ctrl+Alt like the font
            // size keys.
            Command::Settings => {
                Description::new("settings", "Settings", "cmd-,", "ctrl-alt-,").on_windows("ctrl-,")
            }
            Command::ChooseTheme => Description::new("choose-theme", "Choose theme", "", ""),
            Command::OpenConfig => Description::new("open-config", "Open the config file", "", ""),
            Command::MinimizeTerminal => Description::new(
                "minimize-terminal",
                "Minimize terminal",
                "cmd-m",
                "ctrl-shift-m",
            ),
            Command::ZoomTerminal => Description::new(
                "zoom-terminal",
                "Zoom terminal",
                "cmd-shift-enter",
                "ctrl-shift-enter",
            ),
            Command::RestoreMinimized(position) => {
                RESTORE.get(position).copied().unwrap_or(NO_RESTORE)
            }
            // The design's key table has no key for renaming.
            Command::RenameTerminal => {
                Description::new("rename-terminal", "Rename terminal", "", "")
            }
            Command::Copy => Description::new("copy", "Copy", "cmd-c", "ctrl-shift-c"),
            Command::Paste => Description::new("paste", "Paste", "cmd-v", "ctrl-shift-v"),
            Command::SelectAll => {
                Description::new("select-all", "Select all", "cmd-a", "ctrl-shift-a")
            }
            // Ctrl+F on Linux goes to the program, as Ctrl and every other letter do.
            Command::Find => Description::new("find", "Find", "cmd-f", "ctrl-shift-f"),
            Command::ClearScrollback => Description::new(
                "clear-scrollback",
                "Clear scrollback",
                "cmd-k",
                "ctrl-shift-k",
            ),
            // Without Shift, PageUp and PageDown go to the program.
            Command::ScrollPageUp => Description::new(
                "scroll-page-up",
                "Scroll up one page",
                "shift-pageup",
                "shift-pageup",
            ),
            Command::ScrollPageDown => Description::new(
                "scroll-page-down",
                "Scroll down one page",
                "shift-pagedown",
                "shift-pagedown",
            ),
            Command::ScrollToTop => Description::new(
                "scroll-to-top",
                "Scroll to the top",
                "cmd-home",
                "ctrl-shift-home",
            ),
            Command::ScrollToBottom => Description::new(
                "scroll-to-bottom",
                "Scroll to the bottom",
                "cmd-end",
                "ctrl-shift-end",
            ),
            // Linux and Windows have no menu bar, so the palette is where they show the
            // version (`docs/design.md`, Command palette).
            Command::About => Description::new("about", "About Ruta", "", ""),
            // The first launch shows the welcome once, so it needs no key (`docs/design.md`,
            // Welcome).
            Command::ShowWelcome => Description::new("show-welcome", "Show welcome", "", ""),
            // On macOS `⌘` held alone shows the keys, and on Linux and Windows the palette
            // shows them, because a terminal takes Ctrl and Alt held down (`docs/design.md`,
            // Keyboard).
            Command::ShowKeys => Description::new("show-keys", "Show the keys", "", ""),
            // The button in the preview's header moves it, so neither needs a key
            // (`docs/design.md`, Look).
            Command::ShowPreviewBeside => Description::new(
                "show-preview-beside-grid",
                "Show the preview beside the grid",
                "",
                "",
            ),
            Command::ShowPreviewOver => Description::new(
                "show-preview-over-grid",
                "Show the preview over the window",
                "",
                "",
            ),
            Command::Quit => Description::new("quit", "Quit", "cmd-q", "ctrl-shift-q"),
            // It ends what a quit keeps, so no key runs it by accident (`docs/design.md`,
            // Windows and quitting).
            Command::EndAllAndQuit => Description::new(
                "end-all-terminals-and-quit",
                "End all terminals and quit",
                "",
                "",
            ),
            Command::NewWindow => {
                Description::new("new-window", "New window", "cmd-n", "ctrl-shift-n")
            }
            Command::ToggleSidebar => Description::new(
                "toggle-sidebar",
                "Show or hide the sidebar",
                "cmd-b",
                "ctrl-shift-b",
            ),
            // On Linux and Windows, ctrl-shift-e distributes evenly.
            Command::ShowFileTree => Description::new(
                "show-file-tree",
                "Show file tree",
                "cmd-shift-e",
                "ctrl-shift-l",
            ),
            Command::ShowChangesList => Description::new(
                "show-changes-list",
                "Show changes list",
                "cmd-shift-g",
                "ctrl-shift-g",
            ),
            Command::ShowIgnoredFiles => Description::new(
                "show-ignored-files",
                "Show or hide git-ignored files",
                "",
                "",
            ),
            Command::CloseAllFolders => {
                Description::new("close-all-folders", "Close all folders", "", "")
            }
            // On Linux and Windows, ctrl-shift-p opens the command palette.
            Command::FindFile => {
                Description::new("find-file", "Find a file", "cmd-p", "ctrl-shift-j")
            }
            // On Linux and Windows, ctrl-shift-f finds in the terminal's scrollback.
            Command::SearchInFiles => Description::new(
                "search-in-files",
                "Search in files",
                "cmd-shift-f",
                "ctrl-shift-h",
            ),
            // On Linux and Windows, ctrl-shift-c copies in the terminal.
            Command::CopyPath => {
                Description::new("copy-path", "Copy path", "cmd-shift-c", "ctrl-shift-y")
            }
            Command::OpenInEditor => {
                Description::new("open-in-editor", "Open in editor", "cmd-o", "ctrl-shift-o")
            }
            Command::NewTerminalHere => {
                Description::new("new-terminal-here", "New terminal here", "", "")
            }
            Command::ShowInFileManager => {
                Description::new("show-in-file-manager", "Show in file manager", "", "")
            }
            Command::OpenWithDefaultApp => {
                Description::new("open-with-default-app", "Open with default app", "", "")
            }
            Command::PaletteSelectNext => Description::new(
                "palette-select-next",
                "Select the next entry of the palette",
                "down",
                "down",
            ),
            Command::PaletteSelectPrevious => Description::new(
                "palette-select-previous",
                "Select the previous entry of the palette",
                "up",
                "up",
            ),
            Command::PaletteRun => Description::new(
                "palette-run",
                "Run the selected entry of the palette",
                "enter",
                "enter",
            ),
            Command::PaletteDismiss => {
                Description::new("palette-dismiss", "Close the palette", "escape", "escape")
            }
            Command::PaletteOtherAppearance => Description::new(
                "palette-other-appearance",
                "Show the themes of the other appearance",
                "tab",
                "tab",
            ),
            Command::PaletteNextScope => Description::new(
                "palette-next-scope",
                "Show the next scope of the palette",
                "tab",
                "tab",
            ),
            Command::PalettePreviousScope => Description::new(
                "palette-previous-scope",
                "Show the scope before in the palette",
                "shift-tab",
                "shift-tab",
            ),
            Command::SidebarSelectNext => Description::new(
                "sidebar-select-next",
                "Select the next entry",
                "down",
                "down",
            ),
            Command::SidebarSelectPrevious => Description::new(
                "sidebar-select-previous",
                "Select the previous entry",
                "up",
                "up",
            ),
            Command::SidebarOpenFolder => {
                Description::new("sidebar-open-folder", "Open the folder", "right", "right")
            }
            Command::SidebarCloseFolder => {
                Description::new("sidebar-close-folder", "Close the folder", "left", "left")
            }
            Command::SidebarOpenEntry => Description::new(
                "sidebar-open-entry",
                "Open the preview or the diff",
                "enter",
                "enter",
            ),
            Command::SidebarLeave => Description::new(
                "sidebar-leave",
                "Give the keyboard back to the terminal",
                "escape",
                "escape",
            ),
            Command::ClosePreview => {
                Description::new("close-preview", "Close the preview", "escape", "escape")
            }
            // Ctrl+Shift+V pastes in a terminal (`docs/design.md`, Keyboard).
            Command::ToggleMarkdownSource => Description::new(
                "toggle-markdown-source",
                "Switch Markdown between rendered and source",
                "cmd-shift-v",
                "ctrl-shift-r",
            ),
            Command::ToggleSideBySideDiff => Description::new(
                "toggle-side-by-side-diff",
                "Switch a diff between side by side and unified",
                "",
                "",
            ),
        }
    }
}

#[cfg(test)]
mod tests;
