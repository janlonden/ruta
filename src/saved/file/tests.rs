//! These tests write and read state files in a scratch folder.

use super::*;
use crate::preview::{DiffForm, Place};
use crate::saved::tests::two_windows;
use crate::sidebar::{SidebarState, View};
use crate::testing;

#[test]
fn saved_windows_load_back_the_same() {
    let path = testing::folder("round-trip")
        .join("ruta")
        .join("windows.json");
    let saved = Saved {
        windows: two_windows(),
        font_size_change: -3,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert_eq!(load(&path), saved);
}

#[test]
fn the_font_size_change_is_saved_with_no_windows() {
    let path = testing::folder("change-only").join("windows.json");
    let saved = Saved {
        windows: vec![],
        font_size_change: 5,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert_eq!(load(&path).font_size_change, 5);
}

/// Files from before the font size change was saved.
#[test]
fn a_file_without_a_font_size_change_loads_with_the_change_0() {
    let path = testing::folder("no-change").join("windows.json");
    let text = r#"{"windows": [{"bounds": null, "grid": {"columns": 24, "rows": 12},
        "terminals": [{"rect": {"x": 0, "y": 0, "width": 24, "height": 12},
        "folder": "/tmp", "name": null}], "minimized": [], "focused": 0}]}"#;
    std::fs::write(&path, text).unwrap();
    let saved = load(&path);
    assert_eq!(saved.windows.len(), 1);
    assert_eq!(saved.font_size_change, 0);
    assert!(!saved.claude_notifications_declined);
    assert_eq!(saved.diff_form, DiffForm::Unified);
    assert_eq!(saved.preview_place, Place::Over);
    assert_eq!(saved.sidebar_width, None);
    assert_eq!(saved.panel_width, None);
}

/// Files from before the welcome, from a user who updates.
#[test]
fn a_file_with_windows_and_no_record_of_the_welcome_has_seen_it() {
    let path = testing::folder("welcome-update-file").join("windows.json");
    let text = r#"{"windows": [{"bounds": null, "grid": {"columns": 24, "rows": 12},
        "terminals": [{"rect": {"x": 0, "y": 0, "width": 24, "height": 12},
        "folder": "/tmp", "name": null}], "minimized": [], "focused": 0}]}"#;
    std::fs::write(&path, text).unwrap();
    assert!(load(&path).has_seen_welcome());
}

#[test]
fn a_file_without_windows_has_seen_the_welcome_only_with_the_record() {
    let path = testing::folder("welcome-record").join("windows.json");
    std::fs::write(&path, r#"{"windows": []}"#).unwrap();
    assert!(!load(&path).has_seen_welcome());
    std::fs::write(&path, r#"{"windows": [], "welcome_seen": true}"#).unwrap();
    assert!(load(&path).has_seen_welcome());
    assert!(!load(&path.with_file_name("missing.json")).has_seen_welcome());
}

#[test]
fn the_form_of_a_diff_is_saved_with_no_windows() {
    let path = testing::folder("diff-form").join("windows.json");
    let saved = Saved {
        windows: vec![],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::SideBySide,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert_eq!(load(&path).diff_form, DiffForm::SideBySide);
}

#[test]
fn the_place_of_the_preview_is_saved_with_no_windows() {
    let path = testing::folder("preview-place").join("windows.json");
    let saved = Saved {
        windows: vec![],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Beside,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert_eq!(load(&path).preview_place, Place::Beside);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""preview_place": "beside""#), "{text}");
}

#[test]
fn the_sidebar_width_is_saved_with_no_windows() {
    let path = testing::folder("sidebar-width").join("windows.json");
    let saved = Saved {
        windows: vec![],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: Some(42),
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert_eq!(load(&path).sidebar_width, Some(42));
}

#[test]
fn the_answer_not_now_to_claude_codes_notifications_is_saved_with_no_windows() {
    let path = testing::folder("claude-notifications-declined").join("windows.json");
    let saved = Saved {
        windows: vec![],
        font_size_change: 0,
        claude_notifications_declined: true,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &saved).unwrap();
    assert!(load(&path).claude_notifications_declined);
}

#[test]
fn a_window_without_terminals_is_not_loaded() {
    let path = testing::folder("empty-window").join("windows.json");
    let mut windows = two_windows();
    windows[0].terminals.clear();
    windows[0].minimized.clear();
    save(
        &path,
        &Saved {
            windows,
            font_size_change: 0,
            claude_notifications_declined: false,
            diff_form: DiffForm::Unified,
            preview_place: Place::Over,
            sidebar_width: None,
            panel_width: None,
            shell_host: None,
            welcome_seen: false,
        },
    )
    .unwrap();
    assert_eq!(load(&path).windows, vec![two_windows()[1].clone()]);
}

#[test]
fn a_missing_file_loads_no_windows_and_no_change() {
    let path = testing::folder("missing").join("windows.json");
    assert_eq!(load(&path), Saved::default());
}

#[test]
fn an_unreadable_file_loads_no_windows_and_no_change() {
    let path = testing::folder("unreadable").join("windows.json");
    std::fs::write(&path, "{ not json").unwrap();
    assert_eq!(load(&path), Saved::default());
}

/// Files from before the grid size was saved.
#[test]
fn a_file_without_a_grid_size_loads() {
    let path = testing::folder("no-grid-size").join("windows.json");
    let text = r#"{"windows": [{"bounds": null, "terminals": [{"rect": {"x": 0, "y": 0,
        "width": 24, "height": 12}, "folder": "/tmp", "name": null}], "minimized": [],
        "focused": 0}]}"#;
    std::fs::write(&path, text).unwrap();
    let windows = load(&path).windows;
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].grid, None);
}

/// Files from before the sidebar state was saved.
#[test]
fn a_file_without_the_sidebar_state_loads_with_the_sidebar_shown_on_the_file_tree() {
    let path = testing::folder("no-sidebar").join("windows.json");
    let text = r#"{"windows": [{"bounds": null, "grid": {"columns": 24, "rows": 12},
        "terminals": [{"rect": {"x": 0, "y": 0, "width": 24, "height": 12},
        "folder": "/tmp", "name": null}], "minimized": [], "focused": 0}]}"#;
    std::fs::write(&path, text).unwrap();
    let windows = load(&path).windows;
    assert_eq!(windows.len(), 1);
    assert_eq!(
        windows[0].sidebar,
        SidebarState {
            shown: true,
            view: View::FileTree,
        }
    );
}

/// A crash while the app writes leaves part of the new file in the temporary file.
#[test]
fn a_write_cut_off_midway_leaves_the_old_file_whole() {
    let path = testing::folder("cut-off").join("windows.json");
    let old = Saved {
        windows: two_windows(),
        font_size_change: 2,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    save(&path, &old).unwrap();
    let new = Saved {
        windows: vec![two_windows().remove(1)],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    let text = serde_json::to_string_pretty(&new).unwrap();
    std::fs::write(partial_path(&path), &text[..text.len() / 2]).unwrap();
    assert_eq!(load(&path), old);

    save(&path, &new).unwrap();
    assert_eq!(load(&path), new);
}

#[test]
fn a_write_of_windows_taken_earlier_does_not_replace_a_later_one() {
    let path = testing::folder("write-order").join("windows.json");
    let writer = Writer::new(path.clone());
    let later = Saved {
        windows: two_windows(),
        font_size_change: 1,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    let earlier = Saved {
        windows: vec![],
        font_size_change: 0,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    };
    writer.write(&later, 2).unwrap();
    writer.write(&earlier, 1).unwrap();
    assert_eq!(load(&path), later);
}
