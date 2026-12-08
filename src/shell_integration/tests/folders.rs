use std::path::PathBuf;

use super::*;

/// The folder of a complete OSC sequence, given without its introducer and its end.
fn reported(sequence: &[u8]) -> Option<PathBuf> {
    folder(Sequence::Whole(sequence))
}

#[test]
fn an_osc_9_9_sequence_reports_the_windows_folder_in_its_quotes() {
    assert_eq!(
        reported(b"9;9;\"C:\\Users\\jan\\code\""),
        Some(PathBuf::from(r"C:\Users\jan\code"))
    );
}

#[test]
fn an_osc_9_9_sequence_reports_a_folder_without_quotes() {
    assert_eq!(
        reported(b"9;9;C:\\Windows"),
        Some(PathBuf::from(r"C:\Windows"))
    );
}

#[test]
fn an_osc_7_sequence_reports_its_path_percent_decoded() {
    assert_eq!(
        reported(b"7;file://studio.local/Users/jan/My%20Code/%C3%A5r"),
        Some(PathBuf::from("/Users/jan/My Code/år"))
    );
}

#[test]
fn an_osc_7_path_that_starts_with_a_drive_reports_the_drive_first() {
    assert_eq!(
        reported(b"7;file://desktop/C:/Users/jan"),
        Some(PathBuf::from("C:/Users/jan"))
    );
}

#[test]
fn titles_notifications_other_urls_and_empty_paths_report_nothing() {
    let sequences: [&[u8]; 6] = [
        b"0;vim",
        b"9;build done",
        b"7;https://example.com/",
        b"9;9;\"\"",
        b"7;file://host",
        b"99;9;C:\\",
    ];
    for sequence in sequences {
        assert_eq!(reported(sequence), None, "{sequence:?}");
    }
}

#[test]
fn a_sequence_that_the_framing_cut_reports_nothing() {
    let long = format!("9;9;C:\\{}", "a".repeat(100_000));
    assert_eq!(folder(Sequence::Cut(long.as_bytes())), None);
}
