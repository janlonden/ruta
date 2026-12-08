//! Tests of the commands' names, labels and default keys on both platforms.

use super::*;
use crate::grid::Direction;

#[test]
fn every_command_has_its_own_name_and_is_found_by_it() {
    let mut names: Vec<&str> = Command::ALL.iter().map(|command| command.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Command::ALL.len());
    for command in Command::ALL {
        assert_eq!(Command::from_name(command.name()), Some(command));
    }
    assert_eq!(
        Command::from_name("new-terminal"),
        Some(Command::NewTerminal)
    );
    assert_eq!(Command::from_name("New terminal"), None);
}

#[test]
fn the_macos_defaults_are_the_keys_in_the_design() {
    let key = |command: Command| command.default_keys(Platform::MacOs);
    assert_eq!(key(Command::CommandPalette), "cmd-shift-p");
    assert_eq!(key(Command::NewTerminal), "cmd-t");
    assert_eq!(key(Command::CloseTerminal), "cmd-w");
    assert_eq!(key(Command::Focus(Direction::Left)), "cmd-alt-left");
    assert_eq!(key(Command::Focus(Direction::Down)), "cmd-alt-down");
    assert_eq!(key(Command::Swap(Direction::Up)), "cmd-alt-shift-up");
    assert_eq!(key(Command::Resize(Direction::Right)), "cmd-ctrl-right");
    assert_eq!(key(Command::DistributeEvenly), "cmd-e");
    assert_eq!(key(Command::Copy), "cmd-c");
    assert_eq!(key(Command::Paste), "cmd-v");
    assert_eq!(key(Command::Quit), "cmd-q");
}

#[test]
fn the_linux_defaults_use_ctrl_shift_where_macos_uses_cmd() {
    let key = |command: Command| command.default_keys(Platform::Linux);
    assert_eq!(key(Command::CommandPalette), "ctrl-shift-p");
    assert_eq!(key(Command::NewTerminal), "ctrl-shift-t");
    assert_eq!(key(Command::CloseTerminal), "ctrl-shift-w");
    assert_eq!(key(Command::Resize(Direction::Right)), "ctrl-shift-right");
    assert_eq!(key(Command::DistributeEvenly), "ctrl-shift-e");
    assert_eq!(key(Command::Copy), "ctrl-shift-c");
    assert_eq!(key(Command::Paste), "ctrl-shift-v");
    assert_eq!(key(Command::Quit), "ctrl-shift-q");
}

/// The keys that Jan approved on 2026-12-02 and 2026-12-08 for the commands whose Linux keys
/// use Ctrl+Alt with a key that types a character.
const WINDOWS_KEYS: [(&str, &str); 10] = [
    ("reopen-closed-terminal", "ctrl-shift-u"),
    ("increase-font-size", "ctrl-="),
    ("decrease-font-size", "ctrl--"),
    ("reset-font-size", "ctrl-0"),
    ("settings", "ctrl-,"),
    ("restore-minimized-1", "alt-1"),
    ("restore-minimized-2", "alt-2"),
    ("restore-minimized-5", "alt-5"),
    ("restore-minimized-8", "alt-8"),
    ("restore-minimized-9", "alt-9"),
];

#[test]
fn windows_has_its_own_keys_where_the_linux_keys_use_ctrl_alt_with_a_character() {
    for (name, keys) in WINDOWS_KEYS {
        let command = Command::from_name(name).unwrap();
        assert_eq!(command.default_keys(Platform::Windows), keys, "{name}");
    }
}

#[test]
fn windows_has_the_linux_keys_where_they_dont_use_ctrl_alt_with_a_character() {
    let own = |command: Command| {
        command.name().starts_with("restore-minimized-")
            || WINDOWS_KEYS.iter().any(|(name, _)| *name == command.name())
    };
    for command in Command::ALL.into_iter().filter(|command| !own(*command)) {
        assert_eq!(
            command.default_keys(Platform::Windows),
            command.default_keys(Platform::Linux),
            "{}",
            command.name()
        );
    }
}

/// GNOME takes Ctrl+Shift+Alt and an arrow, KDE takes Ctrl+Shift+Super and an arrow, and
/// older Intel graphics drivers on Windows take Ctrl+Alt and an arrow.
#[test]
fn on_linux_and_windows_alt_and_an_arrow_moves_the_focus_and_alt_shift_and_an_arrow_swaps() {
    let expected = [
        (Direction::Left, "alt-left", "alt-shift-left"),
        (Direction::Down, "alt-down", "alt-shift-down"),
        (Direction::Up, "alt-up", "alt-shift-up"),
        (Direction::Right, "alt-right", "alt-shift-right"),
    ];
    for platform in [Platform::Linux, Platform::Windows] {
        for (direction, focus, swap) in expected {
            assert_eq!(Command::Focus(direction).default_keys(platform), focus);
            assert_eq!(Command::Swap(direction).default_keys(platform), swap);
        }
    }
}

/// The modifiers of a keystroke in one order, and its key.
type Stroke<'a> = (Vec<&'a str>, &'a str);

/// Each keystroke of `keys`, so `alt-cmd-left` and `cmd-alt-left` are the same key.
fn strokes(keys: &str) -> Vec<Stroke<'_>> {
    keys.split_whitespace()
        .map(|stroke| {
            // A trailing `-` is the minus key, as in `cmd--`.
            let (modifiers, key) = match stroke.strip_suffix("--") {
                Some(modifiers) => (modifiers, "-"),
                None => stroke.rsplit_once('-').unwrap_or(("", stroke)),
            };
            let mut modifiers: Vec<&str> = modifiers
                .split('-')
                .filter(|modifier| !modifier.is_empty())
                .collect();
            modifiers.sort_unstable();
            (modifiers, key)
        })
        .collect()
}

#[test]
fn no_two_defaults_on_one_platform_share_a_key_where_both_could_run() {
    for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
        let bound: Vec<(Command, Vec<Stroke>)> = Command::ALL
            .into_iter()
            .map(|command| (command, strokes(command.default_keys(platform))))
            .filter(|(_, strokes)| !strokes.is_empty())
            .collect();
        for (index, (first, keys)) in bound.iter().enumerate() {
            for (second, other) in &bound[index + 1..] {
                assert!(
                    keys != other || !first.scope().overlaps(second.scope()),
                    "{platform:?}: {} and {} both have {}",
                    first.name(),
                    second.name(),
                    first.default_keys(platform),
                );
            }
        }
    }
}

/// "Reopen closed terminal" is rare, so on Linux it may take `ctrl-shift-alt-t`.
#[test]
fn no_default_on_linux_or_windows_has_three_modifiers_apart_from_reopening_on_linux() {
    for platform in [Platform::Linux, Platform::Windows] {
        for command in Command::ALL {
            if platform == Platform::Linux && command == Command::ReopenClosedTerminal {
                continue;
            }
            let keys = command.default_keys(platform);
            assert!(
                strokes(keys)
                    .iter()
                    .all(|(modifiers, _)| modifiers.len() < 3),
                "{platform:?}: {} has {keys}",
                command.name(),
            );
        }
    }
}

/// The Ctrl+Shift key of each of these does something else on Linux and Windows, such as
/// `ctrl-shift-d`, which splits side by side.
#[test]
fn linux_and_windows_share_a_ctrl_shift_key_where_the_macos_key_with_ctrl_shift_is_taken() {
    let expected = [
        (
            Command::SplitOneAboveTheOther,
            "cmd-shift-d",
            "ctrl-shift-s",
        ),
        (Command::ShowFileTree, "cmd-shift-e", "ctrl-shift-l"),
        (Command::FindFile, "cmd-p", "ctrl-shift-j"),
        (Command::CopyPath, "cmd-shift-c", "ctrl-shift-y"),
        (Command::ToggleMarkdownSource, "cmd-shift-v", "ctrl-shift-r"),
    ];
    for (command, macos, other) in expected {
        assert_eq!(command.default_keys(Platform::MacOs), macos);
        assert_eq!(command.default_keys(Platform::Linux), other);
        assert_eq!(command.default_keys(Platform::Windows), other);
    }
}

#[test]
fn minimizing_and_restoring_have_keys_and_renaming_has_none() {
    let mac = |command: Command| command.default_keys(Platform::MacOs);
    let linux = |command: Command| command.default_keys(Platform::Linux);
    assert_eq!(mac(Command::MinimizeTerminal), "cmd-m");
    assert_eq!(linux(Command::MinimizeTerminal), "ctrl-shift-m");
    assert_eq!(mac(Command::RestoreMinimized(0)), "cmd-1");
    assert_eq!(mac(Command::RestoreMinimized(8)), "cmd-9");
    assert_eq!(mac(Command::RenameTerminal), "");
    assert_eq!(linux(Command::RenameTerminal), "");
}

/// The minimized bar holds any number of terminals, but only the first nine have a key.
#[test]
fn restoring_a_position_past_the_ninth_has_no_key_and_no_name() {
    for position in [9, 10, 100] {
        let command = Command::RestoreMinimized(position);
        for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
            assert_eq!(command.default_keys(platform), "");
        }
        assert_eq!(Command::from_name(command.name()), None);
    }
}

/// GPUI on Linux reports Ctrl+Shift+1 as `ctrl-!` on a US layout and as other symbols on
/// other layouts, so `ctrl-shift-1` would never match.
#[test]
fn on_linux_restoring_uses_ctrl_alt_and_a_digit_without_shift() {
    let linux = |command: Command| command.default_keys(Platform::Linux);
    assert_eq!(linux(Command::RestoreMinimized(0)), "ctrl-alt-1");
    assert_eq!(linux(Command::RestoreMinimized(8)), "ctrl-alt-9");
}

/// The config check refuses Shift with a digit on Linux, so `ctrl-shift-0` would not load.
#[test]
fn the_font_size_commands_have_cmd_keys_on_macos_and_ctrl_alt_keys_on_linux() {
    let mac = |command: Command| command.default_keys(Platform::MacOs);
    let linux = |command: Command| command.default_keys(Platform::Linux);
    assert_eq!(mac(Command::IncreaseFontSize), "cmd-=");
    assert_eq!(mac(Command::DecreaseFontSize), "cmd--");
    assert_eq!(mac(Command::ResetFontSize), "cmd-0");
    assert_eq!(linux(Command::IncreaseFontSize), "ctrl-alt-=");
    assert_eq!(linux(Command::DecreaseFontSize), "ctrl-alt--");
    assert_eq!(linux(Command::ResetFontSize), "ctrl-alt-0");
    assert_eq!(Command::IncreaseFontSize.name(), "increase-font-size");
    assert_eq!(Command::DecreaseFontSize.name(), "decrease-font-size");
    assert_eq!(Command::ResetFontSize.name(), "reset-font-size");
    assert_eq!(Command::IncreaseFontSize.label(), "Increase font size");
    assert_eq!(Command::DecreaseFontSize.label(), "Decrease font size");
    assert_eq!(Command::ResetFontSize.label(), "Reset font size");
    for command in [
        Command::IncreaseFontSize,
        Command::DecreaseFontSize,
        Command::ResetFontSize,
    ] {
        assert_eq!(command.scope(), Scope::Window);
        assert!(command.in_palette());
    }
}

#[test]
fn copy_and_paste_belong_to_the_terminal_and_quit_to_the_app() {
    assert_eq!(Command::Copy.scope(), Scope::Terminal);
    assert_eq!(Command::Paste.scope(), Scope::Terminal);
    assert_eq!(Command::Quit.scope(), Scope::App);
    assert_eq!(Command::NewTerminal.scope(), Scope::Window);
    assert_eq!(Command::CommandPalette.scope(), Scope::Window);
}

#[test]
fn the_sidebar_has_its_keys_and_showing_ignored_files_has_none() {
    let mac = |command: Command| command.default_keys(Platform::MacOs);
    let linux = |command: Command| command.default_keys(Platform::Linux);
    assert_eq!(mac(Command::ToggleSidebar), "cmd-b");
    assert_eq!(linux(Command::ToggleSidebar), "ctrl-shift-b");
    assert_eq!(mac(Command::ShowFileTree), "cmd-shift-e");
    // On Linux, ctrl-shift-e distributes evenly.
    assert_eq!(linux(Command::ShowFileTree), "ctrl-shift-l");
    assert_eq!(mac(Command::ShowChangesList), "cmd-shift-g");
    assert_eq!(linux(Command::ShowChangesList), "ctrl-shift-g");
    assert_eq!(
        Command::from_name("show-changes-list"),
        Some(Command::ShowChangesList)
    );
    assert_eq!(mac(Command::ShowIgnoredFiles), "");
    assert_eq!(linux(Command::ShowIgnoredFiles), "");
}

#[test]
fn copying_the_path_and_opening_the_editor_work_in_files_and_changes() {
    assert_eq!(Command::CopyPath.scope(), Scope::Sidebar);
    assert_eq!(Command::OpenInEditor.scope(), Scope::Sidebar);
    assert_eq!(Command::ToggleSidebar.scope(), Scope::Window);
    assert_eq!(
        Command::from_name("open-in-editor"),
        Some(Command::OpenInEditor)
    );
}

#[test]
fn the_keys_inside_the_palette_files_and_changes_and_the_preview_are_commands() {
    let both = |command: Command| {
        let mac = command.default_keys(Platform::MacOs);
        assert_eq!(mac, command.default_keys(Platform::Linux));
        (mac, command.scope())
    };
    let named = |name: &str| Command::from_name(name).unwrap();
    assert_eq!(both(named("palette-select-next")), ("down", Scope::Palette));
    assert_eq!(
        both(named("palette-select-previous")),
        ("up", Scope::Palette)
    );
    assert_eq!(both(named("palette-run")), ("enter", Scope::Palette));
    assert_eq!(both(named("palette-dismiss")), ("escape", Scope::Palette));
    assert_eq!(both(named("sidebar-select-next")), ("down", Scope::Sidebar));
    assert_eq!(
        both(named("sidebar-select-previous")),
        ("up", Scope::Sidebar)
    );
    assert_eq!(
        both(named("sidebar-open-folder")),
        ("right", Scope::Sidebar)
    );
    assert_eq!(
        both(named("sidebar-close-folder")),
        ("left", Scope::Sidebar)
    );
    assert_eq!(both(named("sidebar-open-entry")), ("enter", Scope::Sidebar));
    assert_eq!(both(named("sidebar-leave")), ("escape", Scope::Sidebar));
    assert_eq!(both(named("close-preview")), ("escape", Scope::Preview));
}

/// Asserts that the command `name` is in the palette with `label`, the default keys `macos`
/// and `linux`, and `scope`.
fn assert_command(name: &str, label: &str, macos: &str, linux: &str, scope: Scope) {
    let command = Command::from_name(name).unwrap();
    assert_eq!(command.label(), label);
    assert_eq!(command.default_keys(Platform::MacOs), macos);
    assert_eq!(command.default_keys(Platform::Linux), linux);
    assert_eq!(command.scope(), scope);
    assert!(command.in_palette());
}

#[test]
fn select_all_works_in_the_terminal_with_cmd_a_and_ctrl_shift_a() {
    assert_command(
        "select-all",
        "Select all",
        "cmd-a",
        "ctrl-shift-a",
        Scope::Terminal,
    );
}

#[test]
fn clearing_the_scrollback_works_in_the_terminal_with_cmd_k_and_ctrl_shift_k() {
    assert_command(
        "clear-scrollback",
        "Clear scrollback",
        "cmd-k",
        "ctrl-shift-k",
        Scope::Terminal,
    );
}

#[test]
fn find_works_in_the_terminal_with_cmd_f_and_ctrl_shift_f() {
    assert_command("find", "Find", "cmd-f", "ctrl-shift-f", Scope::Terminal);
}

#[test]
fn search_in_files_works_in_the_window_with_cmd_shift_f_and_ctrl_shift_h() {
    assert_command(
        "search-in-files",
        "Search in files",
        "cmd-shift-f",
        "ctrl-shift-h",
        Scope::Window,
    );
    let command = Command::from_name("search-in-files").unwrap();
    assert_eq!(command.default_keys(Platform::Windows), "ctrl-shift-h");
}

#[test]
fn the_scroll_commands_work_in_the_terminal_and_page_with_shift() {
    let terminal = Scope::Terminal;
    let up = "Scroll up one page";
    assert_command(
        "scroll-page-up",
        up,
        "shift-pageup",
        "shift-pageup",
        terminal,
    );
    let down = "Scroll down one page";
    assert_command(
        "scroll-page-down",
        down,
        "shift-pagedown",
        "shift-pagedown",
        terminal,
    );
    let top = "Scroll to the top";
    assert_command(
        "scroll-to-top",
        top,
        "cmd-home",
        "ctrl-shift-home",
        terminal,
    );
    let bottom = "Scroll to the bottom";
    assert_command(
        "scroll-to-bottom",
        bottom,
        "cmd-end",
        "ctrl-shift-end",
        terminal,
    );
}

#[test]
fn the_settings_sheet_opens_in_a_window_with_cmd_comma_and_ctrl_alt_comma() {
    assert_command("settings", "Settings", "cmd-,", "ctrl-alt-,", Scope::Window);
}

#[test]
fn reopening_a_closed_terminal_works_in_a_window_with_cmd_shift_t_or_ctrl_shift_alt_t() {
    assert_command(
        "reopen-closed-terminal",
        "Reopen closed terminal",
        "cmd-shift-t",
        "ctrl-shift-alt-t",
        Scope::Window,
    );
    let command = Command::ReopenClosedTerminal;
    assert_eq!(command.default_keys(Platform::Windows), "ctrl-shift-u");
}

#[test]
fn opening_the_config_file_works_in_a_window_from_the_palette_and_has_no_key() {
    let label = "Open the config file";
    assert_command("open-config", label, "", "", Scope::Window);
}

#[test]
fn full_screen_works_in_a_window_with_ctrl_cmd_f_and_f11() {
    let label = "Enter or leave full screen";
    assert_command(
        "toggle-full-screen",
        label,
        "ctrl-cmd-f",
        "f11",
        Scope::Window,
    );
}

#[test]
fn zooming_a_terminal_works_in_a_window_with_cmd_shift_enter_and_ctrl_shift_enter() {
    assert_command(
        "zoom-terminal",
        "Zoom or unzoom terminal",
        "cmd-shift-enter",
        "ctrl-shift-enter",
        Scope::Window,
    );
}

#[test]
fn closing_all_folders_works_in_the_window_from_the_palette_and_has_no_key() {
    assert_command(
        "close-all-folders",
        "Close all folders",
        "",
        "",
        Scope::Window,
    );
}

#[test]
fn switching_light_and_dark_and_following_the_system_work_from_the_palette_and_have_no_key() {
    assert_command(
        "switch-light-and-dark",
        "Switch light and dark",
        "",
        "",
        Scope::Window,
    );
    assert_command(
        "follow-system-appearance",
        "Follow the system's appearance",
        "",
        "",
        Scope::Window,
    );
    for name in ["switch-light-and-dark", "follow-system-appearance"] {
        let command = Command::from_name(name).unwrap();
        assert_eq!(command.default_keys(Platform::Windows), "");
        assert!(command.in_palette());
    }
}

#[test]
fn about_ruta_works_in_a_window_from_the_palette_and_has_no_key() {
    assert_command("about", "About Ruta", "", "", Scope::Window);
    let about = Command::from_name("about").unwrap();
    assert_eq!(about.default_keys(Platform::Windows), "");
    assert!(about.runs_in_window());
}

#[test]
fn showing_in_the_file_manager_and_opening_with_the_default_app_work_in_the_sidebar() {
    assert_command(
        "show-in-file-manager",
        "Show in file manager",
        "",
        "",
        Scope::Sidebar,
    );
    assert_command(
        "open-with-default-app",
        "Open with default app",
        "",
        "",
        Scope::Sidebar,
    );
}

#[test]
fn the_window_runs_its_own_commands_and_the_sidebars_commands_on_a_path() {
    let runs = |command: Command| command.runs_in_window();
    assert!(runs(Command::NewTerminal));
    assert!(runs(Command::Focus(Direction::Left)));
    assert!(runs(Command::CopyPath));
    assert!(runs(Command::OpenWithDefaultApp));
    assert!(!runs(Command::Copy));
    assert!(!runs(Command::SidebarSelectNext));
    assert!(!runs(Command::PaletteRun));
    assert!(!runs(Command::ClosePreview));
    assert!(!runs(Command::Quit));
}

#[test]
fn switching_markdown_between_rendered_and_source_works_in_the_preview_and_not_the_palette() {
    let command = Command::from_name("toggle-markdown-source").unwrap();
    assert_eq!(command.default_keys(Platform::MacOs), "cmd-shift-v");
    // Ctrl+Shift+V pastes in a terminal.
    assert_eq!(command.default_keys(Platform::Linux), "ctrl-shift-r");
    assert_eq!(command.scope(), Scope::Preview);
    assert!(!command.in_palette());
    assert!(!command.runs_in_window());
}

#[test]
fn new_terminal_here_belongs_to_the_sidebars_context_menu_and_not_the_palette() {
    let command = Command::from_name("new-terminal-here").unwrap();
    assert_eq!(command.default_keys(Platform::MacOs), "");
    assert_eq!(command.scope(), Scope::Sidebar);
    assert!(!command.in_palette());
    assert!(Command::NewTerminalInFolder.in_palette());
}
