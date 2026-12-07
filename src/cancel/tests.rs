//! Tests of the end of a search that nothing wants any more.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

#[test]
fn a_cancel_ends_the_process_that_the_search_waits_on_while_it_prints_nothing() {
    let (cancel, token) = new();
    let mut child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    token.hold(child);
    let started = Instant::now();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        drop(cancel);
    });

    let mut output = Vec::new();
    stdout.read_to_end(&mut output).unwrap();
    token.wait();
    canceller.join().unwrap();
    assert!(token.is_cancelled());
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_process_held_after_the_cancel_ends_at_once() {
    let (cancel, token) = new();
    drop(cancel);
    let mut child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let started = Instant::now();
    token.hold(child);

    stdout.read_to_end(&mut Vec::new()).unwrap();
    token.wait();
    assert!(started.elapsed() < Duration::from_secs(10));
}
