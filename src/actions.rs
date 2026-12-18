//! Every command as a named GPUI action, and the key bindings that refer to the actions. This
//! module is in the shell. The keys come from the config file through `bind_keys`, and
//! `crate::command` lists the commands and their default keys.

use gpui::{
    Action, App, FocusHandle, KeyBinding, KeyBindingContextPredicate, OperatingSystem, Window,
    actions,
};

use crate::command::{Command, Platform, Scope};
use crate::config::{Config, KeyLabel, key_label};
use crate::grid::Direction;

actions!(
    ruta,
    [
        CommandPalette,
        NewTerminal,
        /// Asks for a folder, and opens a terminal there that splits the focused one.
        NewTerminalInFolder,
        /// Splits the focused terminal into a left and a right half.
        SplitSideBySide,
        /// Splits the focused terminal into a top and a bottom half.
        SplitOneAboveTheOther,
        CloseTerminal,
        /// Brings back the terminal that was closed last in the window.
        ReopenClosedTerminal,
        DistributeEvenly,
        /// Makes the font size of every window 1 pixel larger.
        IncreaseFontSize,
        /// Makes the font size of every window 1 pixel smaller.
        DecreaseFontSize,
        /// Clears the change that the two actions above made.
        ResetFontSize,
        /// Forces the opposite of the appearance that shows, through `theme-mode`.
        SwitchLightAndDark,
        /// Shows the system's appearance again, through `theme-mode`.
        FollowSystemAppearance,
        /// Enters full screen, or leaves it.
        ToggleFullScreen,
        /// Opens the command palette on the scope Settings.
        Settings,
        /// Opens "Choose theme" in the command palette's box.
        ChooseTheme,
        /// Opens the config file with the editor command in a new terminal.
        OpenConfig,
        Quit,
        /// Ends every shell of the shell host and quits.
        EndAllAndQuit,
        /// Starts the program file that an install put in place, and quits.
        Restart,
        /// Opens a window with one terminal in the folder of the active window's focused
        /// terminal, or in the home folder.
        NewWindow,
        /// Shows the app's name and version in a dialog.
        About,
        /// Shows the welcome box over the window again.
        ShowWelcome,
        /// Shows the keys bar over the bottom of the grid until the next key or click.
        ShowKeys,
        /// Moves the preview beside the grid.
        ShowPreviewBeside,
        /// Moves the preview over the window.
        ShowPreviewOver,
        /// The system's Minimize of the window menu, which minimizes the window.
        MinimizeWindow,
        /// The system's Zoom of the window menu.
        ZoomWindow,
    ]
);

actions!(
    ruta,
    [
        MinimizeTerminal,
        /// Draws the focused terminal over the whole grid, or ends that.
        ZoomTerminal,
        /// Edits the focused terminal's title. An empty title returns to the automatic one.
        RenameTerminal,
    ]
);

/// Moves the focus to the neighbour in a direction.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = ruta, no_json)]
pub(crate) struct Focus(pub(crate) Direction);

/// Swaps the focused terminal with its neighbour in a direction.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = ruta, no_json)]
pub(crate) struct Swap(pub(crate) Direction);

/// Moves the focused terminal's right edge one cell to the left, or its left edge when the
/// right edge is the window edge, and the same for the other directions.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = ruta, no_json)]
pub(crate) struct Resize(pub(crate) Direction);

/// Restores the terminal at a position on the Shelf, counted from 0.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = ruta, no_json)]
pub(crate) struct RestoreMinimized(pub(crate) usize);

actions!(
    terminal,
    [
        Copy,
        Paste,
        /// Selects every line of the scrollback and the screen.
        SelectAll,
        /// Opens the search row of the terminal, or gives its field the keyboard.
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
    ]
);

actions!(
    ruta,
    [
        ToggleSidebar,
        /// Shows the file tree in the sidebar, shows the sidebar when it is hidden, and gives it
        /// the keyboard.
        ShowFileTree,
        /// Shows the changes list in the sidebar, shows the sidebar when it is hidden, and
        /// gives it the keyboard.
        ShowChangesList,
        ShowIgnoredFiles,
        /// Closes every folder of the file tree.
        CloseAllFolders,
        /// Opens the command palette on Files.
        FindFile,
        /// Opens the command palette on In files.
        SearchInFiles,
        /// Copies the path of the file in the preview, or of the selected entry in the sidebar.
        CopyPath,
        /// Opens the file in the preview, or the selected entry in the sidebar, with the editor
        /// command in a new terminal.
        OpenInEditor,
        /// Opens a terminal that splits the focused one, in the folder of the file in the
        /// preview, or in the selected entry's folder in the sidebar.
        NewTerminalHere,
        /// Selects the file in the preview, or the selected entry in the sidebar, in the file
        /// manager.
        ShowInFileManager,
        /// Opens the file in the preview, or the selected entry in the sidebar, with the
        /// system's default app for it.
        OpenWithDefaultApp,
    ]
);

actions!(
    sidebar,
    [
        SelectNextEntry,
        SelectPreviousEntry,
        /// Opens the selected folder, or moves into it.
        OpenFolder,
        /// Closes the selected folder, or moves to the folder above.
        CloseFolder,
        /// Opens the preview or the diff of the selected entry.
        OpenEntry,
        /// Gives the keyboard back to the focused terminal.
        LeaveSidebar,
        ClosePreview,
        /// Switches a Markdown file in the preview between rendered and source.
        ToggleMarkdownSource,
        /// Switches a diff in the preview between side by side and unified.
        ToggleSideBySideDiff,
    ]
);

actions!(
    palette,
    [
        SelectNext,
        SelectPrevious,
        Confirm,
        Dismiss,
        /// Shows the list of the other appearance in "Choose theme".
        OtherAppearance,
        /// Shows the next scope of the command palette.
        NextScope,
        /// Shows the scope before in the command palette.
        PreviousScope,
    ]
);

/// The key context of a window, where the commands on the grid apply.
pub(crate) const WINDOW_CONTEXT: &str = "Ruta";
/// The key context of a terminal.
pub(crate) const TERMINAL_CONTEXT: &str = "Terminal";
/// The key context of the command palette, and of the context menu and the other lists,
/// which take the same keys.
pub(crate) const PALETTE_CONTEXT: &str = "Palette";
/// The key context of the sidebar, and of the preview over the window.
pub(crate) const SIDEBAR_CONTEXT: &str = "Sidebar";
/// The key context of the preview, inside `SIDEBAR_CONTEXT`.
pub(crate) const PREVIEW_CONTEXT: &str = "Preview";

/// The GPUI action that runs `command`.
pub(crate) fn action(command: Command) -> Box<dyn Action> {
    match command {
        Command::CommandPalette => Box::new(CommandPalette),
        Command::NewTerminal => Box::new(NewTerminal),
        Command::NewTerminalInFolder => Box::new(NewTerminalInFolder),
        Command::SplitSideBySide => Box::new(SplitSideBySide),
        Command::SplitOneAboveTheOther => Box::new(SplitOneAboveTheOther),
        Command::CloseTerminal => Box::new(CloseTerminal),
        Command::ReopenClosedTerminal => Box::new(ReopenClosedTerminal),
        Command::Focus(direction) => Box::new(Focus(direction)),
        Command::Swap(direction) => Box::new(Swap(direction)),
        Command::Resize(direction) => Box::new(Resize(direction)),
        Command::DistributeEvenly => Box::new(DistributeEvenly),
        Command::IncreaseFontSize => Box::new(IncreaseFontSize),
        Command::DecreaseFontSize => Box::new(DecreaseFontSize),
        Command::ResetFontSize => Box::new(ResetFontSize),
        Command::SwitchLightAndDark => Box::new(SwitchLightAndDark),
        Command::FollowSystemAppearance => Box::new(FollowSystemAppearance),
        Command::ToggleFullScreen => Box::new(ToggleFullScreen),
        Command::Settings => Box::new(Settings),
        Command::ChooseTheme => Box::new(ChooseTheme),
        Command::OpenConfig => Box::new(OpenConfig),
        Command::MinimizeTerminal => Box::new(MinimizeTerminal),
        Command::ZoomTerminal => Box::new(ZoomTerminal),
        Command::RestoreMinimized(position) => Box::new(RestoreMinimized(position)),
        Command::RenameTerminal => Box::new(RenameTerminal),
        Command::Copy => Box::new(Copy),
        Command::Paste => Box::new(Paste),
        Command::SelectAll => Box::new(SelectAll),
        Command::Find => Box::new(Find),
        Command::ClearScrollback => Box::new(ClearScrollback),
        Command::ScrollPageUp => Box::new(ScrollPageUp),
        Command::ScrollPageDown => Box::new(ScrollPageDown),
        Command::ScrollToTop => Box::new(ScrollToTop),
        Command::ScrollToBottom => Box::new(ScrollToBottom),
        Command::About => Box::new(About),
        Command::ShowWelcome => Box::new(ShowWelcome),
        Command::ShowKeys => Box::new(ShowKeys),
        Command::ShowPreviewBeside => Box::new(ShowPreviewBeside),
        Command::ShowPreviewOver => Box::new(ShowPreviewOver),
        Command::Quit => Box::new(Quit),
        Command::EndAllAndQuit => Box::new(EndAllAndQuit),
        Command::NewWindow => Box::new(NewWindow),
        Command::ToggleSidebar => Box::new(ToggleSidebar),
        Command::ShowFileTree => Box::new(ShowFileTree),
        Command::ShowChangesList => Box::new(ShowChangesList),
        Command::ShowIgnoredFiles => Box::new(ShowIgnoredFiles),
        Command::CloseAllFolders => Box::new(CloseAllFolders),
        Command::FindFile => Box::new(FindFile),
        Command::SearchInFiles => Box::new(SearchInFiles),
        Command::CopyPath => Box::new(CopyPath),
        Command::OpenInEditor => Box::new(OpenInEditor),
        Command::NewTerminalHere => Box::new(NewTerminalHere),
        Command::ShowInFileManager => Box::new(ShowInFileManager),
        Command::OpenWithDefaultApp => Box::new(OpenWithDefaultApp),
        Command::PaletteSelectNext => Box::new(SelectNext),
        Command::PaletteSelectPrevious => Box::new(SelectPrevious),
        Command::PaletteRun => Box::new(Confirm),
        Command::PaletteDismiss => Box::new(Dismiss),
        Command::PaletteOtherAppearance => Box::new(OtherAppearance),
        Command::PaletteNextScope => Box::new(NextScope),
        Command::PalettePreviousScope => Box::new(PreviousScope),
        Command::SidebarSelectNext => Box::new(SelectNextEntry),
        Command::SidebarSelectPrevious => Box::new(SelectPreviousEntry),
        Command::SidebarOpenFolder => Box::new(OpenFolder),
        Command::SidebarCloseFolder => Box::new(CloseFolder),
        Command::SidebarOpenEntry => Box::new(OpenEntry),
        Command::SidebarLeave => Box::new(LeaveSidebar),
        Command::ClosePreview => Box::new(ClosePreview),
        Command::ToggleMarkdownSource => Box::new(ToggleMarkdownSource),
        Command::ToggleSideBySideDiff => Box::new(ToggleSideBySideDiff),
    }
}

/// Replaces every key binding with the keys of `config`. The keys of GPUI Kit's views are
/// fixed. Where a key of the config file and a key of Kit's field match equally deep, the one
/// later in the keymap wins. A command bound with no context matches as deep as the field, so
/// the field's keys come after the commands and win while the field has the keyboard
/// (`docs/design.md`, section "Keyboard"). The palette's own keys come last, so Up and Down
/// move its selection and not the caret.
///
/// # Panics
///
/// Never in practice. The contexts are constants that parse as predicates.
pub(crate) fn bind_keys(config: &Config, cx: &mut App) {
    crate::kit::init(cx);
    let (palette, commands): (Vec<_>, Vec<_>) = config
        .bindings()
        .partition(|(command, _)| command.scope() == Scope::Palette);
    let app: &App = cx;
    let bind = |(command, keys): (Command, &str)| {
        let predicate = scope_predicate(command.scope()).map(|context| {
            KeyBindingContextPredicate::parse(&context)
                .expect("the contexts are valid predicates")
                .into()
        });
        // The config module has checked the keys, so a failure here is a gap in that check.
        KeyBinding::load(keys, action(command), predicate, false, None, app)
            .inspect_err(|error| eprintln!("ruta: {} = {keys}: {error}", command.name()))
            .ok()
    };
    let bindings: Vec<KeyBinding> = commands
        .into_iter()
        .filter_map(bind)
        .chain(crate::kit::key_bindings(app))
        .chain(palette.into_iter().filter_map(bind))
        .collect();
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
    crate::menu_bar::refresh(cx);
}

/// The key context predicate that a command of `scope` is bound in, or `None` for the whole
/// app.
fn scope_predicate(scope: Scope) -> Option<String> {
    match scope {
        Scope::App => None,
        Scope::Window => Some(WINDOW_CONTEXT.to_string()),
        Scope::Terminal => Some(TERMINAL_CONTEXT.to_string()),
        Scope::Sidebar => Some(SIDEBAR_CONTEXT.to_string()),
        // The palette's keys apply in its query field too, where they match as deep as the
        // field's own keys.
        Scope::Palette => Some(format!(
            "({PALETTE_CONTEXT} > {}) || {PALETTE_CONTEXT}",
            crate::kit::FIELD_CONTEXT
        )),
        Scope::Preview => Some(PREVIEW_CONTEXT.to_string()),
    }
}

/// Binds the default keys of the current platform, as a launch without a config file does.
#[cfg(test)]
pub(crate) fn bind_default_keys(cx: &mut App) {
    bind_keys(&Config::defaults(Platform::current()), cx);
}

/// The keys of a binding as the palette shows them. GPUI's own display writes
/// `ctrl-shift-1` on Linux, where the palette writes `Ctrl+Shift+1`.
fn binding_label(binding: &KeyBinding, platform: Platform) -> KeyLabel {
    let os = match platform {
        Platform::MacOs => OperatingSystem::Mac,
        Platform::Linux => OperatingSystem::Linux,
        Platform::Windows => OperatingSystem::Windows,
    };
    let keys: Vec<String> = binding
        .keystrokes()
        .iter()
        .map(|keystroke| keystroke.unparse(os))
        .collect();
    key_label(&keys.join(" "), platform)
}

/// The key that runs `action`, as the window shows it beside a label: the binding that wins
/// in the element of `within`. A label of the whole window passes the window's own handle.
/// GPUI's lookup without a handle matches the contexts of the last element the frame drew,
/// such as a dragged sidebar entry or a tooltip, and not where the keyboard is.
pub(crate) fn shown_key(
    action: &dyn Action,
    within: &FocusHandle,
    window: &Window,
) -> Option<KeyLabel> {
    window
        .highest_precedence_binding_for_action_in(action, within)
        .map(|binding| binding_label(&binding, Platform::current()))
}

#[cfg(test)]
mod tests;
