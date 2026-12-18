use super::*;
use crate::list::{Key, Reply};

fn labels(rows: &[KeyRow]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            let keys: Vec<&str> = row.keys.iter().map(KeyLabel::as_str).collect();
            let hold = if row.held { "hold " } else { "" };
            format!("{} {hold}{}", row.label, keys.join(" "))
        })
        .collect()
}

#[test]
fn the_last_row_to_read_on_macos_says_that_cmd_held_shows_the_keys() {
    let config = Config::defaults(Platform::MacOs);
    let rows = labels(&key_rows(&config, Platform::MacOs));
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[6], "Show the keys hold ⌘");
}

#[test]
fn the_row_of_the_keys_shows_on_linux_and_windows_only_with_a_key_of_its_own() {
    for platform in [Platform::Linux, Platform::Windows] {
        let rows = key_rows(&Config::defaults(platform), platform);
        assert!(rows.iter().all(|row| row.label != "Show the keys"));
        let config = Config::parse("[keys]\nshow-keys = \"ctrl-shift-x\"\n", platform).unwrap();
        assert_eq!(
            labels(&key_rows(&config, platform))[6],
            "Show the keys Ctrl+Shift+X"
        );
    }
}

#[test]
fn the_rows_to_read_show_the_default_keys_of_linux_and_windows() {
    let linux = Config::defaults(Platform::Linux);
    assert_eq!(
        labels(&key_rows(&linux, Platform::Linux)),
        [
            "Command palette Ctrl+Shift+P",
            "New terminal Ctrl+Shift+T",
            "Split side by side Ctrl+Shift+D",
            "Move the focus Alt+←↓↑→",
            "Find a file Ctrl+Shift+J",
            "Open a file path shown in a terminal Ctrl+click",
        ]
    );
    let windows = Config::defaults(Platform::Windows);
    let rows = labels(&key_rows(&windows, Platform::Windows));
    assert_eq!(rows[4], "Find a file Ctrl+Shift+J");
}

#[test]
fn an_unbound_command_shows_its_row_without_a_key() {
    let config = Config::parse("[keys]\nfind-file = \"\"\n", Platform::MacOs).unwrap();
    let rows = key_rows(&config, Platform::MacOs);
    assert_eq!(rows[4].label, "Find a file");
    assert_eq!(rows[4].keys, Vec::<KeyLabel>::new());
}

#[test]
fn focus_keys_with_other_modifiers_or_keys_show_each_key() {
    let config = Config::parse(
        "[keys]\nfocus-left = \"ctrl-h\"\nfocus-down = \"ctrl-j\"\nfocus-up = \"ctrl-k\"\n\
         focus-right = \"ctrl-l\"\n",
        Platform::MacOs,
    )
    .unwrap();
    assert_eq!(
        labels(&key_rows(&config, Platform::MacOs))[3],
        "Move the focus ⌃H ⌃J ⌃K ⌃L"
    );
}

#[test]
fn focus_keys_with_the_same_modifiers_in_another_order_show_as_one_label() {
    for (focus_left, platform, row) in [
        ("alt-cmd-left", Platform::MacOs, "Move the focus ⌥⌘←↓↑→"),
        (
            "secondary-alt-left",
            Platform::MacOs,
            "Move the focus ⌥⌘←↓↑→",
        ),
        ("Alt-left", Platform::Linux, "Move the focus Alt+←↓↑→"),
    ] {
        let config = Config::parse(
            &format!("[keys]\nfocus-left = \"{focus_left}\"\n"),
            platform,
        )
        .unwrap();
        assert_eq!(labels(&key_rows(&config, platform))[3], row, "{focus_left}");
    }
}

#[test]
fn no_action_row_starts_selected_and_enter_then_does_nothing() {
    let (welcome, reply) = Welcome::new(false).take(Key::Confirm);
    assert_eq!(welcome.selected_index(), None);
    assert_eq!(reply, Reply::Ignored);
}

#[test]
fn the_arrow_keys_move_through_the_action_rows_and_stop_at_the_ends() {
    let down = |welcome: Welcome| welcome.take(Key::Next).0;
    let up = |welcome: Welcome| welcome.take(Key::Previous).0;
    let first = down(Welcome::new(false));
    assert_eq!(first.chosen(), Some(ActionRow::OpenSettings));
    let last = down(first.clone());
    assert_eq!(last.chosen(), Some(ActionRow::Close));
    assert_eq!(down(last.clone()), last);
    assert_eq!(up(first.clone()), first);
    assert_eq!(up(Welcome::new(false)), last);
    assert_eq!(last.take(Key::Confirm).1, Reply::Chosen(ActionRow::Close));
}

#[test]
fn an_offer_that_comes_or_goes_keeps_the_selection_on_its_row() {
    let close = Welcome::new(false).take(Key::Previous).0;
    let offered = close.offering(true);
    assert_eq!(offered.selected_index(), Some(2));
    assert_eq!(offered.chosen(), Some(ActionRow::Close));

    let on_offer = Welcome::new(true).take(Key::Next).0;
    assert_eq!(
        on_offer.chosen(),
        Some(ActionRow::TurnOnClaudeNotifications)
    );
    assert_eq!(on_offer.offering(false).selected_index(), None);
}
