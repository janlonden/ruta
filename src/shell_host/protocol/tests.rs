//! Tests of the messages between the window and the shell host.

use std::collections::BTreeMap;

use super::*;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;

const SIZE: Size = Size {
    columns: 120,
    lines: 36,
    cell_width: 8,
    cell_height: 17,
};

fn every_message_to_the_host() -> Vec<ToHost> {
    vec![
        ToHost::Hello { version: VERSION },
        ToHost::Open {
            request: RequestId(1),
            start: ShellStart {
                shell: Shell {
                    program: "/bin/zsh".into(),
                    args: vec!["-l".into(), "ä b".into()],
                },
                env: BTreeMap::from([
                    ("EDITOR".into(), "hx".into()),
                    ("TERM".into(), String::new()),
                ]),
                folder: PathBuf::from("/Users/jan/code/ruta"),
                size: SIZE,
                scrollback: 10_000,
                restored_text:
                    b"\x1b[31m$ ls\x1b[0m\r\n\x1b[90mRestored from 4 Dec 17:42\x1b[0m\r\n".to_vec(),
                shell_integration: ShellIntegration::On,
            },
        },
        ToHost::Open {
            request: RequestId(u32::MAX),
            start: ShellStart {
                shell: Shell {
                    program: "sh".into(),
                    args: vec![],
                },
                env: BTreeMap::new(),
                folder: PathBuf::from("/"),
                size: SIZE,
                scrollback: 0,
                restored_text: Vec::new(),
                shell_integration: ShellIntegration::Off,
            },
        },
        ToHost::Input {
            shell: ShellId(7),
            bytes: b"ls\r\x1b[A\0\xff".to_vec(),
        },
        ToHost::Resize {
            shell: ShellId(u64::MAX),
            size: SIZE,
        },
        ToHost::End { shell: ShellId(0) },
        ToHost::EndAll,
        ToHost::List {
            request: RequestId(2),
        },
        ToHost::Attach {
            request: RequestId(3),
            shell: ShellId(3),
        },
        ToHost::HandOver {
            request: RequestId(4),
        },
        ToHost::Detach { shell: ShellId(5) },
        ToHost::ClaudeSession {
            shell: ShellId(6),
            session: SessionId::new("83dbcdc2-77e6-4905-acf2-3eb2563223cd"),
        },
        ToHost::ClaudeSession {
            shell: ShellId(6),
            session: None,
        },
        ToHost::ClearScrollback { shell: ShellId(8) },
    ]
}

fn every_message_to_the_window() -> Vec<ToWindow> {
    vec![
        ToWindow::Hello {
            version: VERSION,
            shells: 2,
        },
        ToWindow::Opened {
            request: RequestId(1),
            shell: ShellId(1),
            pid: 4242,
        },
        ToWindow::NotOpened {
            request: RequestId(2),
            problem: "No such file or directory (os error 2)".into(),
        },
        ToWindow::Shells {
            request: RequestId(3),
            running: RunningShells {
                host: HostId(0),
                shells: vec![],
            },
        },
        ToWindow::Shells {
            request: RequestId(4),
            running: RunningShells {
                host: HostId(u64::MAX),
                shells: vec![
                    ListedShell {
                        shell: ShellId(1),
                        pid: 10,
                        size: SIZE,
                        scrollback: 100_000,
                        program: Shell {
                            program: "pwsh.exe".into(),
                            args: vec!["-NoLogo".into()],
                        },
                    },
                    ListedShell {
                        shell: ShellId(2),
                        pid: 11,
                        size: Size {
                            columns: 80,
                            ..SIZE
                        },
                        scrollback: 50,
                        program: Shell {
                            program: "/bin/zsh".into(),
                            args: vec![],
                        },
                    },
                ],
            },
        },
        ToWindow::Output {
            shell: ShellId(2),
            bytes: vec![0, 0x1b, b'[', b'H', 0xff],
        },
        ToWindow::Output {
            shell: ShellId(2),
            bytes: vec![],
        },
        ToWindow::Ended { shell: ShellId(9) },
        ToWindow::NotAttached {
            request: RequestId(5),
        },
        ToWindow::HandedOver {
            request: RequestId(6),
            handed: true,
        },
        ToWindow::HandedOver {
            request: RequestId(7),
            handed: false,
        },
        ToWindow::OpenWindow,
        ToWindow::Replay {
            request: RequestId(8),
            shell: ShellId(2),
            bytes: b"kept\n".to_vec(),
            bell: true,
            folder: None,
        },
        ToWindow::Replay {
            request: RequestId(9),
            shell: ShellId(2),
            bytes: vec![],
            bell: false,
            folder: Some(PathBuf::from("/Users/jan/code")),
        },
        ToWindow::Folder {
            shell: ShellId(4),
            folder: PathBuf::from("/Users/jan/ä b"),
        },
    ]
}

/// The one message in `frame`, which must hold exactly one whole frame.
fn body(frame: &[u8]) -> &[u8] {
    let Ok(Some((body, used))) = next_frame(frame) else {
        panic!("not one whole frame: {frame:?}");
    };
    assert_eq!(used, frame.len());
    body
}

#[test]
fn every_message_to_the_host_round_trips() {
    for message in every_message_to_the_host() {
        assert_eq!(ToHost::decode(body(&message.encode())), Some(message));
    }
}

#[test]
fn every_message_to_the_window_round_trips() {
    for message in every_message_to_the_window() {
        assert_eq!(ToWindow::decode(body(&message.encode())), Some(message));
    }
}

// A change to these bytes changes `VERSION` too, because a shell host of the old version would
// read them wrong.
#[test]
#[cfg(unix)]
fn an_open_keeps_its_bytes() {
    let number = |number: u32| number.to_le_bytes().to_vec();
    let field = |bytes: &[u8]| [number(bytes.len() as u32), bytes.to_vec()].concat();
    let message = ToHost::Open {
        request: RequestId(3),
        start: ShellStart {
            shell: Shell {
                program: "sh".into(),
                args: vec!["-l".into()],
            },
            env: BTreeMap::from([("A".into(), "b".into())]),
            folder: PathBuf::from("/"),
            size: SIZE,
            scrollback: 500,
            restored_text: b"old".to_vec(),
            shell_integration: ShellIntegration::On,
        },
    };
    let fields = [
        vec![OPEN],
        number(3),
        field(b"sh"),
        number(1),
        field(b"-l"),
        number(1),
        field(b"A"),
        field(b"b"),
        field(b"/"),
        vec![120, 0, 36, 0, 8, 0, 17, 0],
        number(500),
        field(b"old"),
        number(1),
    ]
    .concat();
    assert_eq!(body(&message.encode()), fields);
}

#[test]
#[cfg(unix)]
fn a_folder_that_is_not_utf8_round_trips() {
    use std::os::unix::ffi::OsStrExt;
    let folder = PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/caf\xe9"));
    let message = ToHost::Open {
        request: RequestId(1),
        start: ShellStart {
            shell: Shell {
                program: "sh".into(),
                args: vec![],
            },
            env: BTreeMap::new(),
            folder,
            size: SIZE,
            scrollback: 10_000,
            restored_text: Vec::new(),
            shell_integration: ShellIntegration::On,
        },
    };
    assert_eq!(ToHost::decode(body(&message.encode())), Some(message));
}

#[test]
#[cfg(windows)]
fn a_folder_with_an_unpaired_surrogate_round_trips() {
    use std::os::windows::ffi::OsStringExt;
    let folder = PathBuf::from(std::ffi::OsString::from_wide(&[
        u16::from(b'C'),
        u16::from(b':'),
        u16::from(b'\\'),
        0xd800,
    ]));
    let message = ToWindow::Folder {
        shell: ShellId(1),
        folder,
    };
    assert_eq!(ToWindow::decode(body(&message.encode())), Some(message));
}

#[test]
fn utf16_units_round_trip_through_bytes_an_unpaired_surrogate_too() {
    let units = [u16::from(b'C'), 0xd800, 0x00e4, 0xffff];
    let bytes = utf16_bytes(units.iter().copied());
    assert_eq!(bytes, [b'C', 0, 0x00, 0xd8, 0xe4, 0, 0xff, 0xff]);
    assert_eq!(utf16_units(&bytes), Some(units.to_vec()));
}

#[test]
fn an_odd_number_of_bytes_is_no_utf16() {
    assert_eq!(utf16_units(&[b'C', 0, b'D']), None);
}

#[test]
fn a_cut_message_decodes_to_nothing() {
    for message in every_message_to_the_window() {
        let frame = message.encode();
        let body = body(&frame);
        for end in 0..body.len() {
            assert_eq!(
                ToWindow::decode(&body[..end]),
                None,
                "{message:?} cut at {end}"
            );
        }
    }
}

#[test]
fn a_message_with_bytes_after_it_decodes_to_nothing() {
    let mut frame = ToHost::List {
        request: RequestId(1),
    }
    .encode();
    frame.push(0);
    frame[0] += 1;
    assert_eq!(ToHost::decode(body(&frame)), None);
}

#[test]
fn an_unknown_kind_of_message_decodes_to_nothing() {
    assert_eq!(ToHost::decode(&[200]), None);
    assert_eq!(ToWindow::decode(&[200]), None);
}

#[test]
fn frames_split_from_a_stream_one_at_a_time() {
    let stream: Vec<u8> = [
        ToWindow::Ended { shell: ShellId(1) }.encode(),
        ToWindow::Hello {
            version: VERSION,
            shells: 2,
        }
        .encode(),
    ]
    .concat();
    let (first, used) = next_frame(&stream).unwrap().unwrap();
    assert_eq!(
        ToWindow::decode(first),
        Some(ToWindow::Ended { shell: ShellId(1) })
    );
    let (second, rest) = next_frame(&stream[used..]).unwrap().unwrap();
    assert_eq!(
        ToWindow::decode(second),
        Some(ToWindow::Hello {
            version: VERSION,
            shells: 2,
        })
    );
    assert_eq!(used + rest, stream.len());
}

#[test]
fn a_partial_frame_waits_for_more_bytes() {
    let frame = ToHost::Hello { version: VERSION }.encode();
    for end in 0..frame.len() {
        assert_eq!(next_frame(&frame[..end]), Ok(None));
    }
}

#[test]
fn a_frame_longer_than_any_message_is_refused() {
    let length = u32::try_from(MAX_FRAME + 1).unwrap();
    assert_eq!(next_frame(&length.to_le_bytes()), Err(FrameTooLong));
}

#[test]
fn the_hellos_and_end_all_keep_their_bytes_in_every_version() {
    // A window and a shell host of different versions read each other's hello, and the window
    // ends the shell host's shells, so these bytes never change: the length, kind 0 and the
    // version, the shell host's number of shells, and kind 5 alone.
    assert_eq!(
        ToHost::Hello { version: 1 }.encode(),
        [5, 0, 0, 0, 0, 1, 0, 0, 0]
    );
    assert_eq!(
        ToWindow::Hello {
            version: 1,
            shells: 3
        }
        .encode(),
        [9, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0]
    );
    assert_eq!(ToHost::EndAll.encode(), [1, 0, 0, 0, 5]);
}

#[test]
fn a_program_that_prints_this_version_speaks_it() {
    let printed = format!("{VERSION}\n");
    assert!(speaks_this_version(Some(printed.as_bytes())));
}

#[test]
fn a_program_that_prints_another_version_does_not_speak_this_one() {
    let printed = format!("{}\n", VERSION + 1);
    assert!(!speaks_this_version(Some(printed.as_bytes())));
}

#[test]
fn a_program_that_prints_nothing_or_fails_does_not_speak_this_version() {
    assert!(!speaks_this_version(Some(b"")));
    assert!(!speaks_this_version(Some(b"--protocol-version\n")));
    assert!(!speaks_this_version(None));
}

#[test]
fn the_frames_of_borrowed_input_and_output_are_those_of_their_messages() {
    let bytes = b"ls\r\x1b[A";
    let used = vec![9; 100];
    let input = input_frame(ShellId(3), bytes, used.clone());
    let message = ToHost::Input {
        shell: ShellId(3),
        bytes: bytes.to_vec(),
    };
    assert_eq!(input, message.encode());
    let output = output_frame(ShellId(4), bytes, used);
    let message = ToWindow::Output {
        shell: ShellId(4),
        bytes: bytes.to_vec(),
    };
    assert_eq!(output, message.encode());
}

#[test]
fn a_state_longer_than_a_frame_follows_its_replay_in_output_frames() {
    let state: Vec<u8> = (0..MAX_FRAME * 2)
        .map(|index| (index % 251) as u8)
        .collect();
    let folder = PathBuf::from("/Users/jan");
    let frames = replay_frames(RequestId(3), ShellId(5), &state, true, Some(&folder));
    let messages: Vec<ToWindow> = frames
        .iter()
        .map(|frame| {
            assert!(frame.len() <= LENGTH_BYTES + MAX_FRAME);
            ToWindow::decode(body(frame)).unwrap()
        })
        .collect();
    let (first, rest) = messages.split_first().unwrap();
    let ToWindow::Replay {
        request,
        shell,
        bytes,
        bell,
        folder: replayed_folder,
    } = first
    else {
        panic!("the first frame is the replay: {first:?}");
    };
    assert_eq!(
        (*request, *shell, *bell, replayed_folder.as_ref()),
        (RequestId(3), ShellId(5), true, Some(&folder))
    );
    assert_ne!(rest, []);
    let joined = rest.iter().fold(bytes.clone(), |mut joined, message| {
        let ToWindow::Output { shell, bytes } = message else {
            panic!("a later frame is output: {message:?}");
        };
        assert_eq!(*shell, ShellId(5));
        joined.extend(bytes);
        joined
    });
    assert!(joined == state);
}

#[test]
fn a_short_state_is_one_replay() {
    let frames = replay_frames(RequestId(1), ShellId(2), b"state", false, None);
    assert_eq!(frames.len(), 1);
    assert_eq!(
        ToWindow::decode(body(&frames[0])),
        Some(ToWindow::Replay {
            request: RequestId(1),
            shell: ShellId(2),
            bytes: b"state".to_vec(),
            bell: false,
            folder: None,
        })
    );
}
