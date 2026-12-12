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

#[test]
fn about_ruta_works_in_a_window_from_the_palette_and_has_no_key() {
    let about = Command::from_name("about").unwrap();
    assert_eq!(about.label(), "About Ruta");
    assert_eq!(about.default_keys(Platform::MacOs), "");
    assert_eq!(about.default_keys(Platform::Linux), "");
    assert_eq!(about.default_keys(Platform::Windows), "");
    assert_eq!(about.scope(), Scope::Window);
    assert!(about.in_palette(PathInView::Hidden));
    assert!(about.runs_in_window());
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

/// The commands that act on the path of the sidebar's selected entry or the preview's file.
const ON_A_PATH: [Command; 4] = [
    Command::CopyPath,
    Command::OpenInEditor,
    Command::ShowInFileManager,
    Command::OpenWithDefaultApp,
];

#[test]
fn the_palette_lists_the_commands_on_a_path_while_the_window_shows_a_path() {
    for command in ON_A_PATH {
        assert!(command.in_palette(PathInView::Shown), "{command:?}");
    }
    assert!(Command::NewTerminal.in_palette(PathInView::Shown));
}

#[test]
fn the_palette_leaves_out_only_the_commands_on_a_path_while_the_window_shows_no_path() {
    for command in ON_A_PATH {
        assert!(!command.in_palette(PathInView::Hidden), "{command:?}");
    }
    let listed = |command: &&Command| command.in_palette(PathInView::Hidden);
    let shown = |command: &&Command| command.in_palette(PathInView::Shown);
    assert_eq!(
        Command::ALL.iter().filter(listed).count() + ON_A_PATH.len(),
        Command::ALL.iter().filter(shown).count()
    );
}

#[test]
fn the_window_shows_a_path_while_the_sidebar_shows_or_a_preview_is_open() {
    let shown = SidebarState {
        shown: true,
        ..SidebarState::default()
    };
    let hidden = SidebarState {
        shown: false,
        ..SidebarState::default()
    };
    assert_eq!(PathInView::of(shown, false), PathInView::Shown);
    assert_eq!(PathInView::of(hidden, true), PathInView::Shown);
    assert_eq!(PathInView::of(hidden, false), PathInView::Hidden);
}

#[test]
fn switching_markdown_between_rendered_and_source_works_in_the_preview_and_not_the_palette() {
    let command = Command::from_name("toggle-markdown-source").unwrap();
    assert_eq!(command.default_keys(Platform::MacOs), "cmd-shift-v");
    // Ctrl+Shift+V pastes in a terminal.
    assert_eq!(command.default_keys(Platform::Linux), "ctrl-shift-r");
    assert_eq!(command.scope(), Scope::Preview);
    assert!(!command.in_palette(PathInView::Shown));
    assert!(!command.runs_in_window());
}
