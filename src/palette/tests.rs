//! Tests of what the command palette lists, and how typing and the arrow keys change it.

use super::*;
use crate::command::{PathInView, Platform};
use crate::config::Config;
use crate::status::Mark;
use crate::update::{Offer, Update};

fn defaults() -> Config {
    Config::defaults(Platform::MacOs)
}

fn minimized(id: u64, title: &str) -> MinimizedTerminal {
    MinimizedTerminal {
        id: TerminalId(id),
        title: title.into(),
        mark: Mark::Idle,
    }
}

fn labels(palette: &Palette) -> Vec<&str> {
    palette
        .matches()
        .iter()
        .map(|entry| entry.label.as_str())
        .collect()
}

fn key(entry: &Entry) -> Option<&str> {
    entry.key.as_ref().map(KeyLabel::as_str)
}

fn labeled<'a>(entries: &'a [Entry], label: &str) -> &'a Entry {
    entries.iter().find(|entry| entry.label == label).unwrap()
}

/// The palette leaves out itself, the nine restore commands, whose keys the entries of the
/// minimized terminals show, the fourteen commands that move inside the palette, files and
/// changes, or the preview, and "New terminal here", which the sidebar's context menu offers.
const LEFT_OUT: usize = 25;

#[test]
fn the_palette_lists_every_command_but_itself_and_restore_with_its_key() {
    let entries = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    );
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT);
    assert!(entries.iter().all(
        |entry| entry.target != Target::Command(Command::CommandPalette)
            && entry.target != Target::Command(Command::RestoreMinimized(0))
            && entry.target != Target::Command(Command::PaletteDismiss)
            && entry.target != Target::Command(Command::SidebarOpenEntry)
            && entry.target != Target::Command(Command::ClosePreview)
    ));
    let rename = entries
        .iter()
        .find(|entry| entry.target == Target::Command(Command::RenameTerminal))
        .unwrap();
    assert_eq!(rename.label, "Rename terminal");
    assert_eq!(rename.key, None);
    let new_terminal = &entries[0];
    assert_eq!(new_terminal.label, "New terminal");
    assert_eq!(key(new_terminal), Some("⌘T"));
    assert_eq!(new_terminal.target, Target::Command(Command::NewTerminal));
}

#[test]
fn the_keys_follow_the_config_and_the_platform() {
    let config = Config::parse(
        "[keys]\nnew-terminal = \"cmd-y\"\nquit = \"\"\n",
        Platform::MacOs,
    )
    .unwrap();
    let entries = entries(
        &config,
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    );
    let command_key = |command| {
        key(entries
            .iter()
            .find(|entry| entry.target == Target::Command(command))
            .unwrap())
    };
    assert_eq!(command_key(Command::NewTerminal), Some("⌘Y"));
    assert_eq!(command_key(Command::Quit), None);

    let linux = entries_for_linux();
    assert_eq!(key(&linux[0]), Some("Ctrl+Shift+T"));
}

#[test]
fn the_palette_lists_the_splits_with_their_keys() {
    let macos = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    );
    assert_eq!(key(labeled(&macos, "Split side by side")), Some("⌘D"));
    assert_eq!(
        key(labeled(&macos, "Split one above the other")),
        Some("⇧⌘D")
    );
    let linux = entries_for_linux();
    assert_eq!(
        key(labeled(&linux, "Split side by side")),
        Some("Ctrl+Shift+D")
    );
    assert_eq!(
        key(labeled(&linux, "Split one above the other")),
        Some("Ctrl+Shift+S")
    );
}

#[test]
fn the_palette_lists_reopen_closed_terminal_with_its_key() {
    let label = "Reopen closed terminal";
    let macos = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    );
    assert_eq!(key(labeled(&macos, label)), Some("⇧⌘T"));
    let linux = entries_for_linux();
    assert_eq!(key(labeled(&linux, label)), Some("Ctrl+Shift+Alt+T"));
    let windows = entries_for_windows(&[]);
    assert_eq!(key(labeled(&windows, label)), Some("Ctrl+Shift+U"));
}

#[test]
fn the_palette_on_windows_shows_the_windows_keys() {
    let minimized = [minimized(3, "npm run dev")];
    let windows = entries_for_windows(&minimized);
    let shown = |label| key(labeled(&windows, label));
    assert_eq!(shown("Restore npm run dev"), Some("Alt+1"));
    assert_eq!(shown("Split one above the other"), Some("Ctrl+Shift+S"));
    assert_eq!(
        shown("Swap with the terminal to the left"),
        Some("Shift+Alt+Left")
    );
    assert_eq!(shown("Find a file"), Some("Ctrl+Shift+J"));
    assert_eq!(shown("Increase font size"), Some("Ctrl+="));
    assert_eq!(shown("Settings"), Some("Ctrl+,"));
    assert_eq!(shown("Open the config file"), None);
    assert_eq!(shown("New terminal"), Some("Ctrl+Shift+T"));
}

fn entries_for_linux() -> Vec<Entry> {
    entries(
        &Config::defaults(Platform::Linux),
        Platform::Linux,
        &[],
        None,
        PathInView::Shown,
        false,
    )
}

fn entries_for_windows(minimized: &[MinimizedTerminal]) -> Vec<Entry> {
    entries(
        &Config::defaults(Platform::Windows),
        Platform::Windows,
        minimized,
        None,
        PathInView::Shown,
        false,
    )
}

#[test]
fn each_minimized_terminal_has_an_entry_with_its_restore_key_before_the_commands() {
    let minimized = [minimized(3, "npm run dev"), minimized(5, "zsh")];
    let config = Config::parse(
        "[keys]\nrestore-minimized-2 = \"cmd-alt-2\"\n",
        Platform::MacOs,
    )
    .unwrap();
    let entries = entries(
        &config,
        Platform::MacOs,
        &minimized,
        None,
        PathInView::Shown,
        false,
    );
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 2);
    assert_eq!(entries[0].label, "Restore npm run dev");
    assert_eq!(key(&entries[0]), Some("⌘1"));
    assert_eq!(entries[0].target, Target::Minimized(TerminalId(3)));
    assert_eq!(entries[1].label, "Restore zsh");
    assert_eq!(key(&entries[1]), Some("⌥⌘2"));
    assert_eq!(entries[2].target, Target::Command(Command::NewTerminal));
}

#[test]
fn an_update_has_an_install_entry_and_a_release_notes_entry_after_the_minimized_terminals() {
    let minimized = [minimized(3, "npm run dev")];
    let update = Update::example();
    let entries = entries(
        &defaults(),
        Platform::MacOs,
        &minimized,
        Some(Offer::Install(&update)),
        PathInView::Shown,
        false,
    );
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 3);
    assert_eq!(entries[0].target, Target::Minimized(TerminalId(3)));
    assert_eq!(entries[1].label, "Install Ruta 0.4.0");
    assert_eq!(entries[1].key, None);
    assert_eq!(entries[1].target, Target::InstallUpdate);
    assert_eq!(entries[2].label, "Open release notes for 0.4.0");
    assert_eq!(entries[2].key, None);
    assert_eq!(entries[2].target, Target::OpenReleaseNotes);
    assert_eq!(entries[3].target, Target::Command(Command::NewTerminal));
}

#[test]
fn a_restart_lists_restart_ruta_in_place_of_the_install() {
    let update = Update::example();
    let entries = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        Some(Offer::Restart(Some(&update))),
        PathInView::Shown,
        false,
    );
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 2);
    assert_eq!(entries[0].label, "Restart Ruta");
    assert_eq!(entries[0].key, None);
    assert_eq!(entries[0].target, Target::Restart);
    assert_eq!(entries[1].target, Target::OpenReleaseNotes);
    assert_eq!(entries[2].target, Target::Command(Command::NewTerminal));
}

#[test]
fn a_restart_without_an_update_lists_restart_ruta_alone() {
    let entries = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        Some(Offer::Restart(None)),
        PathInView::Shown,
        false,
    );
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 1);
    assert_eq!(entries[0].target, Target::Restart);
    assert_eq!(entries[1].target, Target::Command(Command::NewTerminal));
}

#[test]
fn a_minimized_terminal_after_the_ninth_has_no_key() {
    let minimized: Vec<MinimizedTerminal> =
        (1..=10).map(|n| minimized(n, &format!("sh {n}"))).collect();
    let entries = entries(
        &defaults(),
        Platform::MacOs,
        &minimized,
        None,
        PathInView::Shown,
        false,
    );
    assert_eq!(key(&entries[8]), Some("⌘9"));
    assert_eq!(entries[9].label, "Restore sh 10");
    assert_eq!(entries[9].key, None);
}

#[test]
fn typing_keeps_the_entries_that_contain_every_word_in_any_case() {
    let palette = Palette::new(entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    ));
    let palette = palette.with_query("FOCUS");
    assert_eq!(
        labels(&palette),
        vec!["Focus left", "Focus down", "Focus up", "Focus right"]
    );
    let palette = palette.with_query("FOCUS up");
    assert_eq!(labels(&palette), vec!["Focus up"]);
    let palette = palette.with_query("FOCUS upx");
    assert_eq!(labels(&palette), Vec::<&str>::new());
    assert!(palette.selected().is_none());
}

#[test]
fn a_shorter_query_brings_entries_back() {
    let palette = Palette::new(entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    ));
    let palette = palette.with_query("quité");
    assert_eq!(labels(&palette), Vec::<&str>::new());
    let palette = palette.with_query("quit");
    assert_eq!(palette.query(), "quit");
    assert_eq!(labels(&palette), vec!["Quit", "End all terminals and quit"]);
}

#[test]
fn the_selection_starts_at_the_first_match_and_wraps_around() {
    let palette = Palette::new(entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    ));
    assert_eq!(palette.selected().unwrap().label, "New terminal");
    let palette = palette.select_previous();
    assert_eq!(
        palette.selected().unwrap().label,
        "End all terminals and quit"
    );
    let palette = palette.select_next().select_next();
    assert_eq!(palette.selected().unwrap().label, "New terminal in folder…");

    let palette = palette.with_query("focus");
    assert_eq!(palette.selected().unwrap().label, "Focus left");
    let palette = palette.select_next();
    assert_eq!(palette.selected().unwrap().label, "Focus down");
    let palette = palette.with_query("focus ");
    assert_eq!(palette.selected().unwrap().label, "Focus left");
}

#[test]
fn the_wheel_scrolls_the_rows_and_leaves_the_selection_on_its_entry() {
    let palette = Palette::new(entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    ))
    .scrolled(5.);
    assert_eq!(palette.shown(), 5..17);
    assert_eq!(palette.selected().unwrap().label, "New terminal");
}

#[test]
fn a_query_after_a_scroll_shows_the_best_match_at_the_top_selected() {
    let palette = Palette::new(entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    ))
    .scrolled(5.)
    .with_query("focus");
    assert_eq!(palette.shown(), 0..4);
    assert_eq!(palette.selected().unwrap().label, "Focus left");
}

#[test]
fn the_entry_of_claude_code_s_notifications_comes_last_and_has_no_key() {
    let without = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        false,
    );
    let with = entries(
        &defaults(),
        Platform::MacOs,
        &[],
        None,
        PathInView::Shown,
        true,
    );
    assert_eq!(with.len(), without.len() + 1);
    assert!(
        !with
            .iter()
            .any(|entry| entry.label == "Turn on Claude Code's bell")
    );
    let last = with.last().unwrap();
    assert_eq!(last.label, "Turn on Claude Code's notifications in Ruta");
    assert_eq!(last.key, None);
    assert_eq!(last.target, Target::TurnOnClaudeNotifications);
}
