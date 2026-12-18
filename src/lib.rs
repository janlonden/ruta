//! Ruta arranges terminals on a grid and shows the files and git changes of the focused
//! terminal's folder. Each module is in one layer of `docs/rust-standards.md`:
//!
//! - The pure core has no GPUI types and no I/O: `arrangement`, `bench/line.rs`, `character_cells`,
//!   `claude_notifications/offer.rs`, `claude_session`, `claude_settings`, `closed_terminals`,
//!   `colors`, `command`, `config`, `confirmation`, `cursor`, `dragged_width`, `editor`, `ending`, `file_search`,
//!   `file_tree`, `font_size`, `git/parse.rs`, `grid`, `images` except `images/file.rs`,
//!   `joining_characters`, `keyboard`, `keys`, `keys_bar`, `links`, `list`, `markdown`, `menu`,
//!   `mouse`, `notification_sequence`, `osc`, `output_reader`, `over_grid`, `palette`,
//!   `percent_decoding`, `pointer`, `position`, `preview`, `process/snapshot.rs`,
//!   `process_probe/unix.rs`, `process_probe/windows.rs`, `saved`, `search`, `search_in_files`,
//!   `settings_sheet`,
//!   `shell_host/hosted_shells.rs`, `shell_host/parsed.rs`, `shell_host/protocol.rs`,
//!   `shell_host/protocol/shell_start.rs`, `shell_host/screens.rs`, `shell_host/socket.rs`,
//!   `shell_host/terminal_file.rs`, `shell_integration`, `shell_program`, `shell_quoting`,
//!   `sidebar`, `sidebar_width`, `status`, `status_poll`, `terminal_size`, `theme_picker`,
//!   `theme_trial/rules.rs`, `themes`, `toolbar`, `update` and `welcome`.
//! - The edge does I/O without GPUI: `cancel`, `git`, `local_time`, `locking`, `old_program`,
//!   `process` except `process/snapshot.rs`, `process_probe`, `pty`, `shell_host`, `watch`,
//!   and the files `bench/file.rs`, `claude_session/file.rs`, `claude_settings/file.rs`,
//!   `config/file.rs`, `file_search/find.rs`, `file_tree/read.rs`, `images/file.rs`,
//!   `preview/read.rs`, `saved/file.rs`, `search_in_files/find.rs`, `update/program_file.rs`
//!   and `update/release.rs`.
//! - The shell holds the GPUI views, windows and actions: every other module.

mod actions;
mod arrangement;
pub mod bench;
mod cancel;
mod character_cells;
mod claude_notifications;
mod claude_session;
mod claude_settings;
mod closed_terminals;
mod colors;
mod command;
pub mod config;
mod confirmation;
pub mod confirmation_view;
mod cursor;
mod dragged_width;
mod editor;
mod ending;
mod file_search;
mod file_search_view;
mod file_tree;
mod font_size;
mod git;
mod grid;
mod images;
mod joining_characters;
mod keyboard;
mod keys;
mod keys_bar;
pub mod kit;
mod links;
mod list;
mod list_view;
mod local_time;
mod locking;
mod look;
mod markdown;
mod markdown_view;
mod menu;
mod menu_bar;
mod menu_view;
mod mouse;
mod notification_sequence;
pub mod old_program;
mod osc;
mod output_reader;
mod over_grid;
mod palette;
mod palette_view;
mod percent_decoding;
mod pointer;
mod position;
mod preview;
mod preview_content;
mod preview_view;
mod process;
mod process_probe;
mod pty;
mod rename_field;
mod saved;
mod search;
mod search_in_files;
mod search_in_files_view;
mod search_row;
pub mod settings;
mod settings_sheet;
mod settings_view;
mod shelf;
pub mod shell_host;
mod shell_host_connection;
mod shell_integration;
mod shell_program;
mod shell_quoting;
mod sidebar;
mod sidebar_listing;
mod sidebar_view;
mod sidebar_width;
mod status;
mod status_poll;
mod terminal_size;
mod terminal_view;
mod text_field;
mod theme_picker;
mod theme_picker_view;
mod theme_trial;
mod themes;
mod toolbar;
mod typing;
mod update;
mod updates;
mod watch;
mod welcome;
mod welcome_view;
mod window;
pub mod windows;

/// The app's name, as the menu bar, the About dialog and a window without a focused terminal
/// show it.
pub(crate) const APP_NAME: &str = "Ruta";

/// The running Ruta's version, such as `0.3.0`.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod testing;

/// The tests write keystrokes as the macOS defaults, such as `cmd-t cmd-w`. This turns each
/// default key of a command into that command's default key on the current platform, and
/// leaves the other keystrokes as they are.
#[cfg(test)]
fn test_keys(macos: &str) -> String {
    use command::{Command, Platform};
    macos
        .split(' ')
        .map(|stroke| {
            Command::ALL
                .into_iter()
                .find(|command| command.default_keys(Platform::MacOs) == stroke)
                .map_or(stroke, |command| command.default_keys(Platform::current()))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text system of the screenshot tests, which paint off the main thread.
#[cfg(all(test, unix))]
fn test_text_system() -> std::sync::Arc<dyn gpui::PlatformTextSystem> {
    #[cfg(target_os = "macos")]
    return std::sync::Arc::new(gpui_apple::AppleTextSystem::new());
    #[cfg(target_os = "linux")]
    return std::sync::Arc::new(gpui_wgpu::CosmicTextSystem::new("DejaVu Sans"));
}
