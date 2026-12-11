//! Tests of what the tests of every area share.

use super::*;

#[test]
fn a_test_of_generated_cases_runs_the_small_count_unless_the_variable_asks_for_all() {
    assert_eq!(cases_when(None, 100, 3000), 100);
    assert_eq!(cases_when(Some("all"), 100, 3000), 3000);
    assert_eq!(cases_when(Some("1"), 100, 3000), 100);
    assert_eq!(cases_when(Some(""), 100, 3000), 100);
}

/// The folder that `make` makes on a thread of its own, as the test harness runs each test on
/// a thread of its own, after that thread has ended.
fn folder_after_its_thread(make: impl FnOnce() -> PathBuf + Send + 'static) -> PathBuf {
    std::thread::spawn(move || {
        let folder = make();
        write(&folder, "file", "text");
        folder
    })
    .join()
    .unwrap()
}

#[test]
fn a_folder_that_a_test_makes_is_gone_when_the_test_ends() {
    let folder = folder_after_its_thread(|| folder("gone"));
    assert!(!folder.exists(), "{} is still there", folder.display());
}

#[test]
fn a_folder_that_a_test_makes_is_gone_also_when_the_test_fails() {
    let (sender, receiver) = std::sync::mpsc::channel();
    let failed = std::thread::spawn(move || {
        sender.send(folder("failed")).unwrap();
        panic!("the test fails");
    })
    .join();
    assert!(failed.is_err());
    let folder = receiver.recv().unwrap();
    assert!(!folder.exists(), "{} is still there", folder.display());
}

#[test]
fn a_folder_that_the_tests_share_outlives_the_test_that_makes_it() {
    let folder = folder_after_its_thread(|| shared_folder("outlives"));
    assert!(folder.join("file").exists());
}
