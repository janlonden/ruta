//! Tests of the menus of the macOS menu bar.

use gpui::MenuItem;

use super::*;

/// The names of a menu's actions, with `-` for a separator.
// The menus have no submenu and no system menu of GPUI's MenuItem.
#[allow(clippy::wildcard_enum_match_arm)]
fn names(menu: &Menu) -> Vec<String> {
    menu.items
        .iter()
        .map(|item| match item {
            MenuItem::Action { name, .. } => name.to_string(),
            MenuItem::Separator => "-".into(),
            _ => "?".into(),
        })
        .collect()
}

#[test]
fn the_menus_are_the_ones_the_design_lists() {
    let menus = menus(&[]);
    let titles: Vec<_> = menus.iter().map(|menu| menu.name.to_string()).collect();
    assert_eq!(titles, ["Ruta", "File", "Edit", "View", "Window"]);
    assert_eq!(
        names(&menus[0]),
        [
            "About Ruta",
            "-",
            "Settings…",
            "-",
            "Quit",
            "End all terminals and quit"
        ]
    );
    assert_eq!(
        names(&menus[1]),
        [
            "New window",
            "New terminal",
            "Split side by side",
            "Split one above the other",
            "Close terminal"
        ]
    );
    assert_eq!(
        names(&menus[2]),
        ["Copy", "Paste", "Select all", "Find", "Clear scrollback"]
    );
    assert_eq!(
        names(&menus[3]),
        [
            "Show or hide the sidebar",
            "Show file tree",
            "Show changes list",
            "Command palette",
            "Find a file",
            "Distribute evenly",
            "Increase font size",
            "Decrease font size",
            "Reset font size",
            "Enter or leave full screen"
        ]
    );
    assert_eq!(
        names(&menus[4]),
        [
            "Minimize terminal",
            "Zoom terminal",
            "-",
            "Minimize",
            "Zoom"
        ]
    );
}

#[test]
fn an_item_runs_the_action_of_its_command() {
    let menus = menus(&[]);
    // The test reads only the actions of GPUI's menu items.
    #[allow(clippy::wildcard_enum_match_arm)]
    let action_of = |menu: usize, label: &str| {
        menus[menu]
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action { name, action, .. } if name.as_ref() == label => {
                    Some(action.name())
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(
        action_of(1, "New terminal"),
        action(Command::NewTerminal).name()
    );
    assert_eq!(action_of(2, "Paste"), action(Command::Paste).name());
    assert_eq!(
        action_of(3, "Find a file"),
        action(Command::FindFile).name()
    );
    assert_eq!(action_of(0, "Quit"), action(Command::Quit).name());
    assert_eq!(action_of(0, "Settings…"), action(Command::Settings).name());
    assert_eq!(
        action_of(0, "End all terminals and quit"),
        action(Command::EndAllAndQuit).name()
    );
    assert_eq!(action_of(0, "About Ruta"), action(Command::About).name());
    assert_eq!(
        action_of(3, "Increase font size"),
        action(Command::IncreaseFontSize).name()
    );
}

#[test]
fn the_window_menu_has_one_item_per_minimized_terminal() {
    let menus = menus(&["htop".to_string(), "zsh".to_string()]);
    assert_eq!(
        names(&menus[4]),
        [
            "Minimize terminal",
            "Zoom terminal",
            "Restore htop",
            "Restore zsh",
            "-",
            "Minimize",
            "Zoom"
        ]
    );
    let MenuItem::Action { action, .. } = &menus[4].items[3] else {
        panic!("not an action");
    };
    let restore = action.as_any().downcast_ref::<RestoreMinimized>().unwrap();
    assert_eq!(restore, &RestoreMinimized(1));
}

#[test]
fn each_command_of_the_menu_bar_has_the_palettes_name() {
    // The menus have no submenu and no system menu of GPUI's MenuItem.
    #[allow(clippy::wildcard_enum_match_arm)]
    let items: Vec<_> = menus(&[])
        .into_iter()
        .flat_map(|menu| menu.items)
        .filter_map(|item| match item {
            MenuItem::Action { name, action, .. } => Some((name.to_string(), action)),
            _ => None,
        })
        .collect();
    let commands: Vec<_> = items
        .iter()
        .filter_map(|(name, item_action)| {
            let command = Command::ALL
                .into_iter()
                .find(|command| action(*command).partial_eq(item_action.as_ref()))?;
            Some((command, name.as_str()))
        })
        .collect();
    // Every item but the system's Minimize and Zoom runs a command.
    assert_eq!(commands.len(), items.len() - 2);
    let renamed: Vec<_> = commands
        .into_iter()
        .filter(|(command, name)| *command != Command::Settings && *name != command.label())
        .collect();
    assert_eq!(renamed, []);
}
