use super::*;

#[test]
fn the_first_frame_line_has_the_seconds_since_the_epoch_to_the_microsecond() {
    let since_epoch = Duration::new(1_765_360_000, 123_456_789);
    assert_eq!(
        FirstFrame(since_epoch).to_string(),
        "first-frame 1765360000.123456\n"
    );
}

#[test]
fn a_frame_line_has_its_time_in_milliseconds_to_the_microsecond() {
    assert_eq!(
        Frame(Duration::from_micros(3_214)).to_string(),
        "frame 3.214\n"
    );
    assert_eq!(
        Frame(Duration::from_nanos(40_000_999)).to_string(),
        "frame 40.000\n"
    );
}
