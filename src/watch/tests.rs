//! Tests of which file system events the sidebar, the settings and the preview act on.

use notify::event::{EventKind, Flag};

use super::*;

/// A watcher's event about `paths`.
// The functions under test take the `Result` that a watcher sends, so the helper builds one.
#[allow(clippy::unnecessary_wraps)]
fn event(paths: &[&str]) -> notify::Result<notify::Event> {
    let event = paths
        .iter()
        .fold(notify::Event::new(EventKind::Any), |event, path| {
            event.add_path(path.into())
        });
    Ok(event)
}

#[test]
fn a_change_of_a_file_in_the_tree_matters_to_the_sidebar() {
    let git_dir = Path::new("/repo/.git");
    assert!(matters(&event(&["/repo/src/main.rs"]), Some(git_dir)));
    assert!(matters(&event(&["/repo/.git/index"]), Some(git_dir)));
}

#[test]
fn a_lock_file_in_the_work_tree_matters_to_the_sidebar() {
    let git_dir = Path::new("/repo/.git");
    assert!(matters(&event(&["/repo/Cargo.lock"]), Some(git_dir)));
    assert!(matters(&event(&["/repo/web/yarn.lock"]), Some(git_dir)));
    assert!(matters(&event(&["/home/jan/flake.lock"]), None));
}

#[test]
fn the_lock_files_and_the_object_store_of_git_do_not_matter_to_the_sidebar() {
    let git_dir = Path::new("/repo/.git");
    assert!(!matters(&event(&["/repo/.git/index.lock"]), Some(git_dir)));
    assert!(!matters(
        &event(&["/repo/.git/objects/ab/cd"]),
        Some(git_dir)
    ));
    assert!(!matters(&event(&["/repo/.git/logs/HEAD"]), Some(git_dir)));
}

#[test]
fn an_error_a_rescan_or_an_event_without_paths_always_matters() {
    assert!(matters(&Err(notify::Error::generic("lost")), None));
    assert!(matters(&event(&[]), None));
    let rescan = notify::Event::new(EventKind::Any)
        .set_flag(Flag::Rescan)
        .add_path("/repo/a.lock".into());
    assert!(matters(&Ok(rescan), None));
}

#[test]
fn an_event_may_change_the_config_file_when_a_path_has_its_name_or_it_is_an_error() {
    let config = Path::new("/home/jan/.config/ruta/config.toml");
    assert!(may_change_config(
        &event(&["/private/home/jan/.config/ruta/config.toml"]),
        config,
        &Links::default()
    ));
    assert!(may_change_config(
        &event(&[
            "/home/jan/.config/ruta/.config.toml.swp",
            "/home/jan/.config/ruta/config.toml"
        ]),
        config,
        &Links::default()
    ));
    assert!(!may_change_config(
        &event(&["/home/jan/.config/ruta/state.json"]),
        config,
        &Links::default()
    ));
    assert!(may_change_config(
        &Err(notify::Error::generic("lost")),
        config,
        &Links::default()
    ));
}

#[test]
fn an_event_about_the_target_of_a_linked_config_file_may_change_the_config() {
    let config = Path::new("/home/jan/.config/ruta/config.toml");
    let links = Links {
        files: vec!["/home/jan/dotfiles/ruta.toml".into()],
        themes_folder: None,
    };
    let may_change = |path: &str| may_change_config(&event(&[path]), config, &links);
    assert!(may_change("/home/jan/dotfiles/ruta.toml"));
    assert!(!may_change("/home/jan/dotfiles/zshrc"));
}

#[test]
fn an_event_about_a_theme_file_in_the_target_of_a_linked_themes_folder_may_change_the_config() {
    let config = Path::new("/home/jan/.config/ruta/config.toml");
    let links = Links {
        files: Vec::new(),
        themes_folder: Some("/home/jan/dotfiles/ruta-themes".into()),
    };
    let may_change = |path: &str| may_change_config(&event(&[path]), config, &links);
    assert!(may_change("/home/jan/dotfiles/ruta-themes/paper.toml"));
    assert!(!may_change(
        "/home/jan/dotfiles/ruta-themes/.paper.toml.swp"
    ));
    assert!(!may_change("/home/jan/dotfiles/zshrc"));
}

#[test]
fn an_event_about_a_theme_file_or_the_themes_folder_may_change_the_config() {
    let config = Path::new("/home/jan/.config/ruta/config.toml");
    let may_change = |path: &str| may_change_config(&event(&[path]), config, &Links::default());
    assert!(may_change(
        "/private/home/jan/.config/ruta/themes/paper.toml"
    ));
    assert!(may_change("/home/jan/.config/ruta/themes"));
    assert!(!may_change("/home/jan/.config/ruta/themes/.paper.toml.swp"));
    assert!(!may_change("/home/jan/.config/ruta/backup/paper.toml"));
}

#[test]
fn an_error_is_not_about_the_file_in_the_preview() {
    let file = Path::new("/repo/notes.md");
    assert!(!is_about(&Err(notify::Error::generic("lost")), file));
    assert!(is_about(&event(&["/repo/notes.md"]), file));
}

#[test]
fn a_link_whose_folder_cant_be_watched_keeps_the_watch_of_the_config_folder() {
    let folder = crate::testing::folder("watch-unwatchable-link");
    let path = folder.join("ruta").join("config.toml");
    let (mut watch, mut events, problems) = ConfigWatch::start(&path);
    assert!(problems.is_empty());
    // A folder that is gone can't be watched on any platform, as a folder without the
    // permission to read it can't be on Linux.
    let gone = folder.join("gone");
    let problems = watch.follow(Links {
        files: vec![gone.join("ruta.toml")],
        themes_folder: None,
    });
    let problems: Vec<String> = problems.iter().map(|error| format!("{error:#}")).collect();
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with(&format!("{} can't be watched", gone.display())),
        "{problems:?}"
    );

    std::fs::write(&path, "[grid]\ncolumns = 30\n").unwrap();
    let start = std::time::Instant::now();
    let changed = loop {
        match events.try_recv() {
            Ok(event) if watch.may_change(&event) => break true,
            Ok(_) => {}
            Err(_) if start.elapsed() > std::time::Duration::from_secs(10) => break false,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    assert!(changed, "no event of the config file came");
}
