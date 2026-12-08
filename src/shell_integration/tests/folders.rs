use std::path::PathBuf;

use super::*;

fn scanned(reads: &[&[u8]]) -> Option<PathBuf> {
    let mut sequences = Sequences::keeping(FOLDER_NUMBERS);
    reads
        .iter()
        .flat_map(|read| read.iter())
        .fold(None, |last, &byte| {
            sequences.step(byte).and_then(folder).or(last)
        })
}

#[test]
fn an_osc_9_9_sequence_reports_the_windows_folder_in_its_quotes() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;\"C:\\Users\\jan\\code\"\x1b\\PS C:\\Users\\jan\\code> "]),
        Some(PathBuf::from(r"C:\Users\jan\code"))
    );
}

#[test]
fn an_osc_9_9_sequence_reports_a_folder_without_quotes() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;C:\\Windows\x1b\\C:\\Windows>"]),
        Some(PathBuf::from(r"C:\Windows"))
    );
}

#[test]
fn an_osc_7_sequence_reports_its_path_percent_decoded() {
    assert_eq!(
        scanned(&[b"\x1b]7;file://studio.local/Users/jan/My%20Code/%C3%A5r\x07$ "]),
        Some(PathBuf::from("/Users/jan/My Code/år"))
    );
}

#[test]
fn an_osc_7_path_that_starts_with_a_drive_reports_the_drive_first() {
    assert_eq!(
        scanned(&[b"\x1b]7;file://desktop/C:/Users/jan\x1b\\"]),
        Some(PathBuf::from("C:/Users/jan"))
    );
}

#[test]
fn a_sequence_split_across_two_reads_reports_its_folder_wherever_the_split_falls() {
    let output: &[u8] =
        b"text\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]7;file:///tmp/a%20b\x1b\\$ ";
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            scanned(&[first, second]),
            Some(PathBuf::from("/tmp/a b")),
            "split at {split}"
        );
    }
}

#[test]
fn titles_notifications_other_urls_and_plain_text_report_nothing() {
    assert_eq!(
        scanned(&[
            b"\x1b]0;vim\x07\x1b]9;build done\x07\x1b]7;https://example.com/\x07",
            b"\x1b]9;9;\"\"\x1b\\\x1b[1mbold ] 9;9;C:\\ \x1b]7;file://host\x07",
        ]),
        None
    );
}

#[test]
fn a_sequence_that_an_escape_cuts_off_reports_nothing_and_the_next_one_still_reports() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;C:\\cut\x1b[0m\x1b]9;9;C:\\cut\x1b]9;9;D:\\work\x07"]),
        Some(PathBuf::from(r"D:\work"))
    );
}

#[test]
fn a_sequence_longer_than_any_path_reports_nothing_and_the_next_one_still_reports() {
    let long = format!("\x1b]9;9;C:\\{}\x07", "a".repeat(100_000));
    assert_eq!(scanned(&[long.as_bytes()]), None);
    assert_eq!(
        scanned(&[long.as_bytes(), b"\x1b]9;9;C:\\short\x07"]),
        Some(PathBuf::from(r"C:\short"))
    );
}
