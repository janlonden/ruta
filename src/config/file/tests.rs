//! These tests read config files from a scratch folder.

use super::*;

#[test]
fn a_missing_file_gives_the_defaults() {
    let path = std::env::temp_dir().join(format!("ruta-missing-{}.toml", std::process::id()));
    assert_eq!(
        load(&path, Platform::MacOs),
        Ok(Config::defaults(Platform::MacOs))
    );
}

#[test]
fn a_file_is_read_from_disk() {
    let path = std::env::temp_dir().join(format!("ruta-load-{}.toml", std::process::id()));
    std::fs::write(&path, "[grid]\ncolumns = 30\n").unwrap();
    assert_eq!(load(&path, Platform::MacOs).unwrap().grid.columns(), 30);
    std::fs::write(&path, "[grid]\ncolumns = 3\n").unwrap();
    assert!(load(&path, Platform::MacOs).is_err());
    std::fs::remove_file(&path).unwrap();
}
