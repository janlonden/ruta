//! Tests of what the command palette lists, and how typing and the arrow keys change it.

use super::*;
use crate::command::{Command, PathInView, Platform};
use crate::config::{Config, KeyLabel};
use crate::grid::{Rect, TerminalId};
use crate::list::Key;
use crate::search_in_files::Hit;
use crate::settings_scope::{Defaults, Input, Row as SettingRow, Setting, Step, Written};
use crate::status::{Mark, TitledTerminal};
use crate::update::{Offer, Update};

fn defaults() -> Config {
    Config::defaults(Platform::MacOs)
}

fn titled(id: u64, title: &str) -> TitledTerminal {
    TitledTerminal {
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

/// The palette leaves out itself, the nine restore commands, whose keys the rows of the
/// minimized terminals show, the sixteen commands that move inside the palette, files and
/// changes, or the preview, and "New terminal here", which the sidebar's context menu offers.
const LEFT_OUT: usize = 27;

#[test]
fn the_palette_lists_every_command_but_itself_and_restore_with_its_key() {
    let entries = entries_for_macos();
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
    let entries = Listing {
        config,
        ..Listing::macos()
    }
    .entries();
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
    let macos = entries_for_macos();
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
    let macos = entries_for_macos();
    assert_eq!(key(labeled(&macos, label)), Some("⇧⌘T"));
    let linux = entries_for_linux();
    assert_eq!(key(labeled(&linux, label)), Some("Ctrl+Shift+Alt+T"));
    let windows = entries_for_windows();
    assert_eq!(key(labeled(&windows, label)), Some("Ctrl+Shift+U"));
}

#[test]
fn the_palette_on_windows_shows_the_windows_keys() {
    let windows = entries_for_windows();
    let shown = |label| key(labeled(&windows, label));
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

/// What the palette lists its commands from, on macOS with the default keys, no update, a
/// path in view and no offer of Claude Code's notifications. A test changes the fields its
/// case is about.
struct Listing<'a> {
    config: Config,
    platform: Platform,
    offer: Option<Offer<'a>>,
    offers_claude_notifications: bool,
}

impl<'a> Listing<'a> {
    fn macos() -> Listing<'a> {
        Listing {
            config: defaults(),
            platform: Platform::MacOs,
            offer: None,
            offers_claude_notifications: false,
        }
    }

    fn entries(&self) -> Vec<Entry> {
        commands(
            &self.config,
            self.platform,
            self.offer,
            PathInView::Shown,
            self.offers_claude_notifications,
        )
    }
}

fn entries_for_macos() -> Vec<Entry> {
    Listing::macos().entries()
}

fn entries_for_linux() -> Vec<Entry> {
    Listing {
        config: Config::defaults(Platform::Linux),
        platform: Platform::Linux,
        ..Listing::macos()
    }
    .entries()
}

fn entries_for_windows() -> Vec<Entry> {
    Listing {
        config: Config::defaults(Platform::Windows),
        platform: Platform::Windows,
        ..Listing::macos()
    }
    .entries()
}

#[test]
fn an_update_has_an_install_entry_and_a_release_notes_entry_before_the_commands() {
    let update = Update::example();
    let entries = Listing {
        offer: Some(Offer::Install(&update)),
        ..Listing::macos()
    }
    .entries();
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 2);
    assert_eq!(entries[0].label, "Install Ruta 0.4.0");
    assert_eq!(entries[0].key, None);
    assert_eq!(entries[0].target, Target::InstallUpdate);
    assert_eq!(entries[1].label, "Open release notes for 0.4.0");
    assert_eq!(entries[1].key, None);
    assert_eq!(entries[1].target, Target::OpenReleaseNotes);
    assert_eq!(entries[2].target, Target::Command(Command::NewTerminal));
}

#[test]
fn a_restart_lists_restart_ruta_in_place_of_the_install() {
    let update = Update::example();
    let entries = Listing {
        offer: Some(Offer::Restart(Some(&update))),
        ..Listing::macos()
    }
    .entries();
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 2);
    assert_eq!(entries[0].label, "Restart Ruta");
    assert_eq!(entries[0].key, None);
    assert_eq!(entries[0].target, Target::Restart);
    assert_eq!(entries[1].target, Target::OpenReleaseNotes);
    assert_eq!(entries[2].target, Target::Command(Command::NewTerminal));
}

#[test]
fn a_restart_without_an_update_lists_restart_ruta_alone() {
    let entries = Listing {
        offer: Some(Offer::Restart(None)),
        ..Listing::macos()
    }
    .entries();
    assert_eq!(entries.len(), Command::ALL.len() - LEFT_OUT + 1);
    assert_eq!(entries[0].target, Target::Restart);
    assert_eq!(entries[1].target, Target::Command(Command::NewTerminal));
}

#[test]
fn typing_keeps_the_entries_that_contain_every_word_in_any_case() {
    let palette = commands_palette();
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
    let palette = commands_palette();
    let palette = palette.with_query("quité");
    assert_eq!(labels(&palette), Vec::<&str>::new());
    let palette = palette.with_query("quit");
    assert_eq!(palette.query(), "quit");
    assert_eq!(labels(&palette), vec!["Quit", "End all terminals and quit"]);
}

#[test]
fn the_selection_starts_at_the_first_match_and_wraps_around() {
    let palette = commands_palette();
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
    let palette = commands_palette().scrolled(5.);
    assert_eq!(palette.shown(), 5..17);
    assert_eq!(palette.selected().unwrap().label, "New terminal");
}

#[test]
fn a_query_after_a_scroll_shows_the_best_match_at_the_top_selected() {
    let palette = commands_palette().scrolled(5.).with_query("focus");
    assert_eq!(palette.shown(), 0..4);
    assert_eq!(palette.selected().unwrap().label, "Focus left");
}

#[test]
fn the_entry_of_claude_code_s_notifications_comes_last_and_has_no_key() {
    let without = entries_for_macos();
    let with = Listing {
        offers_claude_notifications: true,
        ..Listing::macos()
    }
    .entries();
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

fn commands_palette() -> Palette {
    Palette::new(Scope::Commands, Vec::new(), entries_for_macos())
}

/// A rectangle at column `x` and row `y`. The palette orders the terminals by where they start.
fn at(x: u16, y: u16) -> Rect {
    Rect {
        x,
        y,
        width: 4,
        height: 2,
    }
}

/// The rows of a window with "vim" on the grid's left half, "cargo" at its top right with the
/// focus and "zsh" under it, the grid listing them in another order, and "npm run dev" and
/// "htop" on the Shelf.
fn terminal_entries() -> Vec<Entry> {
    let on_grid = [
        (titled(3, "zsh"), at(12, 6)),
        (titled(1, "vim"), at(0, 0)),
        (titled(2, "cargo"), at(12, 0)),
    ];
    let minimized = [titled(4, "npm run dev"), titled(5, "htop")];
    terminals(
        &defaults(),
        Platform::MacOs,
        &on_grid,
        Some(TerminalId(2)),
        &minimized,
    )
}

fn palette_on(scope: Scope) -> Palette {
    Palette::new(scope, terminal_entries(), entries_for_macos())
}

/// The rows that the palette lists, a heading as `# ` and its text.
fn rows(palette: &Palette) -> Vec<String> {
    palette
        .rows()
        .iter()
        .map(|row| match row {
            Row::Heading(group) => format!("# {}", group.heading()),
            Row::Entry(entry) => entry.label.clone(),
            Row::File(path) => path.display().to_string(),
            Row::Setting(SettingRow::Setting(setting)) => setting.label().to_string(),
            Row::Setting(SettingRow::OpenConfig) => "Open the config file".to_string(),
        })
        .collect()
}

fn selected_label(palette: &Palette) -> &str {
    &palette.selected().unwrap().label
}

#[test]
fn terminals_lists_the_grid_in_reading_order_then_the_minimized_ones_in_the_shelfs_order() {
    let palette = palette_on(Scope::Terminals);
    assert_eq!(
        rows(&palette),
        ["vim", "cargo", "zsh", "npm run dev", "htop"]
    );
}

#[test]
fn a_terminals_row_has_its_mark_and_says_which_has_the_focus_and_which_are_minimized() {
    let entries = terminal_entries();
    let notes: Vec<Option<&str>> = entries.iter().map(|entry| entry.note).collect();
    assert_eq!(
        notes,
        [
            None,
            Some("has the focus"),
            None,
            Some("minimized"),
            Some("minimized")
        ]
    );
    assert!(entries.iter().all(|entry| entry.mark == Some(Mark::Idle)));
    let keys: Vec<Option<&str>> = entries.iter().map(key).collect();
    assert_eq!(keys, [None, None, None, Some("⌘1"), Some("⌘2")]);
}

#[test]
fn a_minimized_terminals_row_shows_the_restore_key_of_its_place_from_the_config() {
    let config = Config::parse(
        "[keys]\nrestore-minimized-2 = \"cmd-alt-2\"\n",
        Platform::MacOs,
    )
    .unwrap();
    let minimized: Vec<TitledTerminal> = (1..=10).map(|n| titled(n, &format!("sh {n}"))).collect();
    let entries = terminals(&config, Platform::MacOs, &[], None, &minimized);
    assert_eq!(key(&entries[0]), Some("⌘1"));
    assert_eq!(key(&entries[1]), Some("⌥⌘2"));
    assert_eq!(key(&entries[8]), Some("⌘9"));
    assert_eq!(entries[9].key, None);
}

#[test]
fn enter_on_a_terminals_row_gives_that_terminal_the_keyboard() {
    let palette = palette_on(Scope::Terminals);
    assert_eq!(
        palette.chosen(),
        Some(Choice::Run(Target::Terminal(TerminalId(1))))
    );
    let minimized = palette.select_next().select_next().select_next();
    assert_eq!(selected_label(&minimized), "npm run dev");
    assert_eq!(
        minimized.chosen(),
        Some(Choice::Run(Target::Terminal(TerminalId(4))))
    );
}

#[test]
fn all_with_an_empty_query_shows_the_terminals_then_every_command_under_headings() {
    let shown = rows(&palette_on(Scope::All));
    assert_eq!(
        shown[..8],
        [
            "# Terminals",
            "vim",
            "cargo",
            "zsh",
            "npm run dev",
            "htop",
            "# Commands",
            "New terminal"
        ]
    );
    assert_eq!(shown.len(), 7 + entries_for_macos().len());
}

#[test]
fn all_with_a_query_shows_at_most_5_matches_of_each_group_in_order() {
    let palette = palette_on(Scope::All).with_query("O");
    let shown = rows(&palette);
    assert_eq!(shown[..4], ["# Terminals", "cargo", "htop", "# Commands"]);
    let commands = &shown[4..];
    assert_eq!(commands.len(), 5, "{commands:?}");
    assert!(
        commands
            .iter()
            .all(|label| label.to_lowercase().contains('o'))
    );
    let in_commands = rows(&palette_on(Scope::Commands).with_query("O"));
    assert_eq!(commands, &in_commands[..5]);
    assert!(in_commands.len() > 5);
}

#[test]
fn a_group_without_a_match_shows_nothing_in_all() {
    let palette = palette_on(Scope::All).with_query("htop");
    assert_eq!(rows(&palette), ["# Terminals", "htop"]);
    let palette = palette.with_query("split side");
    assert_eq!(rows(&palette), ["# Commands", "Split side by side"]);
}

#[test]
fn terminals_and_commands_show_their_own_rows_without_headings() {
    let terminals = palette_on(Scope::Terminals).with_query("o");
    assert_eq!(rows(&terminals), ["cargo", "htop"]);
    let commands = palette_on(Scope::Commands);
    assert_eq!(rows(&commands)[0], "New terminal");
    assert_eq!(rows(&commands).len(), entries_for_macos().len());
}

#[test]
fn tab_shows_the_next_scope_and_shift_tab_the_one_before_and_the_query_stays() {
    let palette = palette_on(Scope::All).with_query("zsh");
    let next = palette.clone().next_scope();
    assert_eq!(next.scope(), Scope::Terminals);
    assert_eq!(next.query(), "zsh");
    assert_eq!(rows(&next), ["zsh"]);
    let next = next.next_scope();
    assert_eq!(next.scope(), Scope::Commands);
    assert_eq!(next.clone().next_scope().scope(), Scope::Files);
    assert_eq!(palette.previous_scope().scope(), Scope::Settings);
    assert_eq!(Scope::InFiles.next(), Scope::Settings);
    assert_eq!(Scope::Settings.next(), Scope::All);
    assert_eq!(next.previous_scope().scope(), Scope::Terminals);
}

#[test]
fn a_new_scope_selects_its_first_row() {
    let palette = palette_on(Scope::Terminals).select_next().select_next();
    assert_eq!(selected_label(&palette), "zsh");
    assert_eq!(selected_label(&palette.next_scope()), "New terminal");
}

#[test]
fn the_selection_starts_on_the_first_entry_and_steps_over_the_headings() {
    let palette = palette_on(Scope::All);
    assert_eq!(selected_label(&palette), "vim");
    let last = palette.select_previous();
    assert_eq!(selected_label(&last), "End all terminals and quit");
    let first = last.select_next();
    assert_eq!(selected_label(&first), "vim");
    let command = (0..5).fold(first, |palette, _| palette.select_next());
    assert_eq!(selected_label(&command), "New terminal");
    assert_eq!(selected_label(&command.select_previous()), "htop");
}

#[test]
fn all_shows_12_rows_with_the_headings_and_the_first_entry_of_the_list_brings_its_heading_back() {
    let palette = palette_on(Scope::All);
    assert_eq!(palette.shown(), 0..12);
    let at_end = palette.select_previous();
    assert_eq!(at_end.shown().end, at_end.rows().len());
    assert_eq!(at_end.select_next().shown(), 0..12);
}

/// The palette on `scope` with the settings of macOS too.
fn with_settings(scope: Scope) -> Palette {
    palette_on(scope).with_settings(SettingsScope::new(Platform::MacOs))
}

#[test]
fn settings_lists_each_setting_then_the_config_file_without_headings() {
    let palette = with_settings(Scope::Settings);
    assert_eq!(
        rows(&palette),
        [
            "Font",
            "Font size",
            "Appearance",
            "Theme for light",
            "Theme for dark",
            "Shell",
            "Shell integration",
            "Option as Meta",
            "Editor",
            "Check for updates",
            "Notify after seconds",
            "Open the config file",
        ]
    );
    assert_eq!(
        palette.selected_setting(),
        Some(SettingRow::Setting(Setting::FontFamily))
    );
    assert_eq!(palette.notes(), Vec::<std::borrow::Cow<str>>::new());
}

#[test]
fn settings_filters_by_label_key_and_explanation_and_keeps_the_config_file() {
    let palette = with_settings(Scope::Settings);
    assert_eq!(
        rows(&palette.clone().with_query("check-for")),
        ["Check for updates", "Open the config file"]
    );
    let nothing = palette.with_query("htop");
    assert_eq!(rows(&nothing), ["Open the config file"]);
    assert_eq!(nothing.notes(), ["No setting matches"]);
}

#[test]
fn all_shows_the_settings_only_for_a_query_at_most_5_after_the_commands() {
    let empty = rows(&with_settings(Scope::All));
    assert!(!empty.contains(&"# Settings".to_string()), "{empty:?}");
    let shown = rows(&with_settings(Scope::All).with_query("theme"));
    let heading = shown.iter().position(|row| row == "# Settings").unwrap();
    assert_eq!(
        shown[heading..],
        [
            "# Settings",
            "Appearance",
            "Theme for light",
            "Theme for dark"
        ]
    );
    let many = rows(&with_settings(Scope::All).with_query("e"));
    let heading = many.iter().position(|row| row == "# Settings").unwrap();
    assert_eq!(many[heading + 1..].len(), 5, "{many:?}");
    assert!(!many.contains(&"Open the config file".to_string()));
}

#[test]
fn a_setting_row_runs_nothing_by_itself_and_the_settings_answer_enter_on_it() {
    let config = defaults();
    let palette = with_settings(Scope::Settings).select_next();
    assert_eq!(palette.chosen(), None);
    let (palette, answer) =
        palette.answer(Input::Key(Key::Confirm), "", &config, &settings_defaults());
    assert_eq!(answer.step, Step::Edit(Setting::FontSize));
    assert_eq!(
        palette.settings().editing(),
        Some((Setting::FontSize, "12"))
    );
}

#[test]
fn an_arrow_key_writes_the_open_field_and_moves_the_palettes_selection() {
    let config = defaults();
    let open = with_settings(Scope::Settings).with_query("font");
    assert_eq!(palette_selected(&open), "Font");
    let (open, _) = open.answer(Input::Key(Key::Confirm), "", &config, &settings_defaults());
    let (moved, answer) = open.answer(
        Input::Key(Key::Next),
        "Menlo",
        &config,
        &settings_defaults(),
    );
    assert_eq!(
        answer.field,
        Some((Setting::FontFamily, Written::Text("Menlo".into())))
    );
    assert_eq!(moved.settings().editing(), None);
    assert_eq!(
        moved.selected_setting(),
        Some(SettingRow::Setting(Setting::FontSize))
    );
}

#[test]
fn a_click_on_a_settings_row_selects_it_in_the_palette() {
    let config = defaults();
    let palette = with_settings(Scope::Settings);
    let click = Input::Click(SettingRow::Setting(Setting::CheckForUpdates));
    let (palette, answer) = palette.answer(click, "", &config, &settings_defaults());
    assert_eq!(
        answer.step,
        Step::Write(Setting::CheckForUpdates, Written::Bool(false))
    );
    assert_eq!(
        palette.selected_setting(),
        Some(SettingRow::Setting(Setting::CheckForUpdates))
    );
    assert_eq!(palette.selected_index(), 9);
}

fn settings_defaults() -> Defaults {
    Defaults::new(
        crate::shell_program::Shell {
            program: "/bin/zsh".into(),
            args: vec!["-l".into()],
        },
        "vi",
    )
}

/// The label of the selected row, an entry's or a setting's.
fn palette_selected(palette: &Palette) -> String {
    rows(palette)[palette.selected_index()].clone()
}

#[test]
fn all_shows_the_matching_files_after_the_commands_only_for_a_query() {
    let files = ["notes.txt", "src/zsh.rs", "zsh/a.txt"]
        .map(PathBuf::from)
        .to_vec();
    let palette = palette_on(Scope::All).with_files(files);
    assert!(!rows(&palette).contains(&"# Files".to_string()));
    let shown = rows(&palette.with_query("zsh"));
    assert_eq!(
        shown,
        ["# Terminals", "zsh", "# Files", "src/zsh.rs", "zsh/a.txt"]
    );
}

#[test]
fn files_arriving_in_all_select_the_first_file_when_nothing_else_matches() {
    let palette = palette_on(Scope::All).with_query("notes");
    assert_eq!(palette.chosen(), None);
    let palette = palette.with_files(vec![PathBuf::from("notes.txt")]);
    assert_eq!(
        palette.chosen(),
        Some(Choice::File(PathBuf::from("notes.txt")))
    );
}

#[test]
fn files_and_in_files_keep_their_own_selection_and_choose_a_file_or_a_line() {
    let files = vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")];
    let palette = palette_on(Scope::Files).with_files(files).select_next();
    assert_eq!(palette.chosen(), Some(Choice::File(PathBuf::from("b.txt"))));

    let palette = palette.with_query("needle").next_scope();
    assert!(palette.searches_lines_again());
    let (palette, query) = palette.searching_lines();
    let query = query.unwrap();
    assert!(!palette.searches_lines_again());
    let hit = Hit::new(3, "a needle", &query);
    let palette = palette.with_hits(vec![(PathBuf::from("a.txt"), hit.clone())]);
    assert_eq!(
        palette.chosen(),
        Some(Choice::Line(PathBuf::from("a.txt"), hit.position()))
    );
}

#[test]
fn files_arriving_in_all_keep_the_selected_file_selected() {
    let files = ["src/a/main.rs", "src/b/main.rs"]
        .map(PathBuf::from)
        .to_vec();
    let palette = palette_on(Scope::All)
        .with_query("main.rs")
        .with_files(files)
        .select_next();
    let picked = Some(Choice::File(PathBuf::from("src/b/main.rs")));
    assert_eq!(palette.chosen(), picked);
    let palette = palette.with_files(vec![PathBuf::from("main.rs")]);
    assert_eq!(rows(&palette)[1], "main.rs");
    assert_eq!(palette.chosen(), picked);
}

#[test]
fn files_and_in_files_select_their_first_row_again_when_they_show_again() {
    let files = ["a.rs", "b.rs", "c.rs"].map(PathBuf::from).to_vec();
    let palette = palette_on(Scope::Files)
        .with_query("rs")
        .with_files(files)
        .select_next()
        .select_next()
        .next_scope()
        .previous_scope();
    assert_eq!(palette.chosen(), Some(Choice::File(PathBuf::from("a.rs"))));
    // The selection is on the best match again, so a better match that arrives takes it.
    let palette = palette.with_files(vec![PathBuf::from("rs")]);
    assert_eq!(palette.chosen(), Some(Choice::File(PathBuf::from("rs"))));

    let (palette, query) = palette.next_scope().searching_lines();
    let query = query.unwrap();
    let first = Hit::new(1, "rs one", &query);
    let second = Hit::new(2, "rs two", &query);
    let palette = palette
        .with_hits(vec![
            (PathBuf::from("a.rs"), first.clone()),
            (PathBuf::from("a.rs"), second),
        ])
        .select_next()
        .previous_scope()
        .next_scope();
    assert_eq!(
        palette.chosen(),
        Some(Choice::Line(PathBuf::from("a.rs"), first.position()))
    );
}

#[test]
fn all_says_how_many_files_it_read_and_not_nothing_matches_while_it_reads_them() {
    let palette = palette_on(Scope::All)
        .reading_files()
        .with_query("notes")
        .with_files(vec![PathBuf::from("a.txt")]);
    assert_eq!(palette.notes(), ["Reading files: 1"]);
    assert_eq!(palette.files_read(false).notes(), ["Nothing matches"]);
}

#[test]
fn files_and_in_files_say_that_there_is_no_folder_until_the_folder_is_found() {
    let palette = palette_on(Scope::Files).without_folder().with_query("main");
    assert!(!palette.wants_files());
    assert_eq!(palette.notes(), ["No folder to search"]);
    let (palette, _) = palette.next_scope().searching_lines();
    let palette = palette.lines_found(false);
    assert_eq!(palette.notes(), ["No folder to search"]);
    assert_eq!(palette.count(), None);

    let palette = palette.with_folder();
    assert!(palette.searches_lines_again());
    assert!(palette.previous_scope().wants_files());
}

#[test]
fn a_box_with_room_for_fewer_rows_keeps_the_selected_row_among_the_rows_that_show() {
    let palette = (0..7).fold(commands_palette().fitting(5), |palette, _| {
        palette.select_next()
    });
    assert_eq!(palette.shown(), 3..8);
    assert_eq!(palette.clone().with_query("").shown(), 0..5);

    let files = (0..20).map(|index| PathBuf::from(format!("a{index:02}.rs")));
    let files = palette
        .with_scope(Scope::Files)
        .with_query("a")
        .with_files(files.collect())
        .fitting(4);
    let files = (0..5).fold(files, |files, _| files.select_next());
    assert_eq!(files.shown(), 2..6);

    let (lines, query) = files.next_scope().searching_lines();
    let query = query.unwrap();
    let hits = (1..20).map(|line| (PathBuf::from("a.rs"), Hit::new(line, "a hit", &query)));
    let lines = lines.with_hits(hits.collect());
    assert_eq!(lines.shown(), 0..4);
}

#[test]
fn in_all_a_file_that_the_palette_selected_by_itself_gives_way_to_a_better_match() {
    let palette = palette_on(Scope::All)
        .with_query("main.rs")
        .with_files(vec![PathBuf::from("src/a/main.rs")]);
    let weaker = Some(Choice::File(PathBuf::from("src/a/main.rs")));
    assert_eq!(palette.chosen(), weaker);
    let palette = palette.with_files(vec![PathBuf::from("main.rs")]);
    assert_eq!(
        palette.chosen(),
        Some(Choice::File(PathBuf::from("main.rs")))
    );
}

#[test]
fn in_all_a_file_moved_to_that_leaves_the_top_five_leaves_the_selection_on_the_last_file() {
    let first = (1..=5).map(|index| PathBuf::from(format!("a/vim{index}")));
    let palette = (0..5).fold(
        palette_on(Scope::All)
            .with_query("vim")
            .with_files(first.collect()),
        |palette, _| palette.select_next(),
    );
    assert_eq!(
        palette.chosen(),
        Some(Choice::File(PathBuf::from("a/vim5")))
    );
    let better = [0, 6, 7, 8, 9].map(|index| PathBuf::from(format!("vim{index}")));
    let palette = palette.with_files(better.to_vec());
    assert_eq!(rows(&palette).last().map(String::as_str), Some("vim9"));
    assert_eq!(palette.chosen(), Some(Choice::File(PathBuf::from("vim9"))));
}

#[test]
fn in_all_a_box_with_room_for_one_row_shows_the_selected_entry_under_its_heading() {
    let palette = palette_on(Scope::All).fitting(1);
    let shown = palette.shown();
    assert_eq!(&rows(&palette)[shown.clone()], ["# Terminals", "vim"]);
    assert!(shown.contains(&palette.selected_index()));
    let palette = palette.with_query("split").fitting(1);
    let shown = palette.shown();
    assert_eq!(&rows(&palette)[shown], ["# Commands", "Split side by side"]);
}

#[test]
fn in_all_a_box_with_room_for_no_row_shows_the_selected_entry_alone_after_the_arrows_and_wraps() {
    let palette = palette_on(Scope::All).fitting(0);
    let count = rows(&palette).len();
    let shows_only_the_selection = |palette: &Palette| {
        assert_eq!(
            palette.shown(),
            palette.selected_index()..palette.selected_index() + 1
        );
    };
    shows_only_the_selection(&palette);
    // Down through every entry wraps to the first, and up from the first wraps to the last.
    let palette = (0..count).fold(palette, |palette, _| {
        let palette = palette.select_next();
        shows_only_the_selection(&palette);
        palette
    });
    (0..count).fold(palette, |palette, _| {
        let palette = palette.select_previous();
        shows_only_the_selection(&palette);
        palette
    });
}
