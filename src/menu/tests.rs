//! Tests of what the context menu lists and how its selection moves.

use super::*;

fn defaults() -> Config {
    Config::defaults(Platform::MacOs)
}

fn labels(menu: &Menu) -> Vec<&str> {
    menu.items().iter().map(|item| item.label).collect()
}

fn key(item: &Item) -> Option<&str> {
    item.key.as_ref().map(KeyLabel::as_str)
}

#[test]
fn a_terminal_menu_lists_eight_actions_with_their_keys() {
    let menu = Menu::for_terminal(&defaults(), Platform::MacOs);
    assert_eq!(
        labels(&menu),
        [
            "New terminal",
            "Split side by side",
            "Split one above the other",
            "Minimize",
            "Zoom",
            "Close",
            "Rename",
            "Distribute evenly"
        ]
    );
    let keys: Vec<_> = menu.items().iter().map(key).collect();
    assert_eq!(
        keys,
        [
            Some("⌘T"),
            Some("⌘D"),
            Some("⇧⌘D"),
            Some("⌘M"),
            Some("⇧⌘↩"),
            Some("⌘W"),
            None,
            Some("⌘E")
        ]
    );
    assert_eq!(
        menu.items()[4].choice,
        Choice::Command(Command::ZoomTerminal)
    );
    assert_eq!(
        menu.items()[5].choice,
        Choice::Command(Command::CloseTerminal)
    );
}

#[test]
fn the_keys_follow_the_config_and_the_platform() {
    let config = Config::parse("[keys]\nnew-terminal = \"cmd-y\"\n", Platform::MacOs).unwrap();
    let menu = Menu::for_terminal(&config, Platform::MacOs);
    assert_eq!(key(&menu.items()[0]), Some("⌘Y"));
    let linux = Menu::for_terminal(&Config::defaults(Platform::Linux), Platform::Linux);
    assert_eq!(key(&linux.items()[0]), Some("Ctrl+Shift+T"));
}

#[test]
fn a_minimized_terminal_offers_restore_with_the_key_of_its_position_and_close() {
    let menu = Menu::for_minimized(TerminalId(7), 1, &defaults(), Platform::MacOs);
    assert_eq!(labels(&menu), ["Restore", "Close"]);
    assert_eq!(key(&menu.items()[0]), Some("⌘2"));
    assert_eq!(menu.items()[0].choice, Choice::Restore(TerminalId(7)));
    assert_eq!(menu.items()[1].key, None);
    assert_eq!(
        menu.items()[1].choice,
        Choice::CloseMinimized(TerminalId(7))
    );
}

#[test]
fn a_sidebar_entry_offers_its_path_commands_a_terminal_in_its_folder_and_closing_all_folders() {
    let path = PathBuf::from("/repo/a.txt");
    let folder = PathBuf::from("/repo");
    let menu = Menu::for_sidebar_entry(path.clone(), folder.clone(), &defaults(), Platform::MacOs);
    assert_eq!(
        labels(&menu),
        [
            "Copy path",
            "Open in editor",
            "New terminal here",
            "Show in file manager",
            "Open with default app",
            "Close all folders"
        ]
    );
    assert_eq!(key(&menu.items()[0]), Some("⇧⌘C"));
    assert_eq!(key(&menu.items()[1]), Some("⌘O"));
    assert!(menu.items()[2..].iter().all(|item| item.key.is_none()));
    assert_eq!(menu.items()[0].choice, Choice::CopyPath(path.clone()));
    assert_eq!(menu.items()[1].choice, Choice::OpenInEditor(path.clone()));
    assert_eq!(menu.items()[2].choice, Choice::NewTerminalIn(folder));
    assert_eq!(
        menu.items()[3].choice,
        Choice::Handoff(Handoff::ShowInFileManager, path.clone())
    );
    assert_eq!(
        menu.items()[4].choice,
        Choice::Handoff(Handoff::OpenWithDefaultApp, path)
    );
    assert_eq!(
        menu.items()[5].choice,
        Choice::Command(Command::CloseAllFolders)
    );
}

#[test]
fn a_right_click_in_the_text_without_a_selection_offers_paste_select_all_find_and_clear_scrollback()
{
    let menu = Menu::for_text(false, None, &defaults(), Platform::MacOs);
    assert_eq!(
        labels(&menu),
        ["Paste", "Select all", "Find", "Clear scrollback"]
    );
    let keys: Vec<_> = menu.items().iter().map(key).collect();
    assert_eq!(keys, [Some("⌘V"), Some("⌘A"), Some("⌘F"), Some("⌘K")]);
    assert_eq!(menu.items()[0].choice, Choice::Command(Command::Paste));
    assert_eq!(
        menu.items()[3].choice,
        Choice::Command(Command::ClearScrollback)
    );
}

#[test]
fn a_selection_puts_copy_first() {
    let menu = Menu::for_text(
        true,
        None,
        &Config::defaults(Platform::Linux),
        Platform::Linux,
    );
    assert_eq!(
        labels(&menu),
        ["Copy", "Paste", "Select all", "Find", "Clear scrollback"]
    );
    assert_eq!(key(&menu.items()[0]), Some("Ctrl+Shift+C"));
    assert_eq!(menu.items()[0].choice, Choice::Command(Command::Copy));
}

#[test]
fn a_url_adds_open_link_and_copy_link_which_copies_the_url() {
    let url = "https://example.com/42".to_string();
    let link = TextMenuLink {
        target: Target::Url(url.clone()),
        text: url.clone(),
    };
    let menu = Menu::for_text(true, Some(link), &defaults(), Platform::MacOs);
    assert_eq!(
        labels(&menu),
        [
            "Open link",
            "Copy link",
            "Copy",
            "Paste",
            "Select all",
            "Find",
            "Clear scrollback"
        ]
    );
    assert_eq!(menu.items()[0].key, None);
    assert_eq!(menu.items()[1].key, None);
    assert_eq!(
        menu.items()[0].choice,
        Choice::OpenLink(Target::Url(url.clone()))
    );
    assert_eq!(menu.items()[1].choice, Choice::CopyLink(url));
}

#[test]
fn an_osc_8_link_copies_its_uri_and_not_the_text_it_shows() {
    let link = TextMenuLink {
        target: Target::Url("mailto:jan@example.com".to_string()),
        text: "mail".to_string(),
    };
    let menu = Menu::for_text(false, Some(link), &defaults(), Platform::MacOs);
    assert_eq!(
        menu.items()[1].choice,
        Choice::CopyLink("mailto:jan@example.com".to_string())
    );
}

#[test]
fn a_checked_path_opens_its_file_and_copies_as_the_text_shows_it() {
    let target = Target::File {
        path: PathBuf::from("/repo/src/grid.rs"),
        position: Some(crate::position::Position {
            line: 42,
            column: Some(7),
        }),
    };
    let link = TextMenuLink {
        target: target.clone(),
        text: "src/grid.rs:42:7".to_string(),
    };
    let menu = Menu::for_text(false, Some(link), &defaults(), Platform::MacOs);
    assert_eq!(labels(&menu)[..2], ["Open link", "Copy link"]);
    assert_eq!(menu.items()[0].choice, Choice::OpenLink(target));
    assert_eq!(
        menu.items()[1].choice,
        Choice::CopyLink("src/grid.rs:42:7".to_string())
    );
}

#[test]
fn the_arrows_move_the_selection_and_wrap() {
    let menu = Menu::for_minimized(TerminalId(1), 0, &defaults(), Platform::MacOs);
    assert_eq!(menu.selected_index(), 0);
    let menu = menu.select_next();
    assert_eq!(menu.selected().unwrap().label, "Close");
    let menu = menu.select_next();
    assert_eq!(menu.selected().unwrap().label, "Restore");
    let menu = menu.select_previous();
    assert_eq!(menu.selected().unwrap().label, "Close");
}

const MENU: Area = Area {
    width: 200.,
    height: 100.,
};

const WINDOW: Area = Area {
    width: 800.,
    height: 600.,
};

#[test]
fn the_menu_opens_at_the_pointer() {
    let at = Position { x: 300., y: 200. };
    assert_eq!(placed(at, MENU, WINDOW, 4.), at);
}

#[test]
fn a_menu_near_the_right_or_bottom_edge_moves_in_to_stay_inside_the_window() {
    let at = Position { x: 750., y: 580. };
    assert_eq!(placed(at, MENU, WINDOW, 4.), Position { x: 596., y: 496. });
}

#[test]
fn a_menu_near_the_left_or_top_edge_keeps_the_margin() {
    let at = Position { x: 1., y: 0. };
    assert_eq!(placed(at, MENU, WINDOW, 4.), Position { x: 4., y: 4. });
}
