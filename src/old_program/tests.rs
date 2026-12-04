use super::*;
use crate::testing;

#[test]
fn removing_the_old_program_deletes_ruta_exe_old_and_keeps_ruta_exe() {
    let folder = testing::folder("old-program");
    std::fs::write(folder.join("ruta.exe"), "new").unwrap();
    std::fs::write(folder.join("ruta.exe.old"), "old").unwrap();

    remove(&folder);

    assert!(!folder.join("ruta.exe.old").exists());
    assert_eq!(
        std::fs::read_to_string(folder.join("ruta.exe")).unwrap(),
        "new"
    );
}

#[test]
fn removing_the_old_program_from_a_folder_without_one_leaves_the_folder_as_it_was() {
    let folder = testing::folder("no-old-program");
    std::fs::write(folder.join("ruta.exe"), "new").unwrap();

    remove(&folder);

    let names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["ruta.exe"]);
}

#[test]
fn removing_the_old_programs_deletes_each_numbered_one_and_keeps_other_files() {
    let folder = testing::folder("numbered-old-programs");
    for name in [
        "ruta.exe",
        "ruta.exe.old",
        "ruta.exe.old-1",
        "ruta.exe.old-12",
        "ruta.exe.old-notes",
        "ruta.exe.new",
    ] {
        std::fs::write(folder.join(name), name).unwrap();
    }

    remove(&folder);

    let mut names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["ruta.exe", "ruta.exe.new", "ruta.exe.old-notes"]);
}
