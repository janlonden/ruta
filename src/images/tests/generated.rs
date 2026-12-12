//! Tests of many generated inputs for the images that programs draw: Kitty's graphics
//! protocol, sixel, iTerm2's inline files, and Ruta's own commands of the state of a shell
//! host's terminal, which a program can print too (`docs/design.md`, Terminal features). The
//! inputs are valid commands with near-valid changes, split into reads at random places.

use std::collections::BTreeSet;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;

use super::*;
use crate::testing::{self, Random, near_valid, reads};

/// The sizes of the images, in pixels: small ones, ones of 16 and 64 MiB decoded, and ones
/// past the limit.
const SIZES: &[(u32, u32)] = &[
    (1, 1),
    (3, 2),
    (8, 16),
    (40, 7),
    (2048, 2048),
    (4096, 4096),
    (4097, 4096),
    (65535, 65535),
];

/// What the design says of a command as it was generated, before any change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
    /// The command was changed, so only the rules of every command hold.
    Changed,
    /// It draws nothing, and gets a reply with `EINVAL` when it names an image and `q` lets
    /// errors through: shared memory, animation, Unicode placeholders and relative placements.
    Unsupported { replies: bool },
    /// It leaves the cursor where it was before the command (`C=1`).
    CursorStays,
    /// A sixel image: no reply, and the cursor stays in the image's first column.
    Sixel,
    /// An inline file that draws nothing and gets no reply: a download, or a part without a
    /// multipart file before it.
    InlineNothing,
    /// An inline file: no reply, and a placement no wider than the columns from the cursor to
    /// the right edge.
    Inline,
    /// Any other command.
    Valid,
}

/// A generated command and its rule.
struct Generated {
    bytes: Vec<u8>,
    rule: Rule,
}

/// The data of an image in a format that the protocols read, of one of `SIZES`, with the
/// format's number in Kitty's protocol and the raw size it needs.
fn image_data(random: &mut Random) -> (u32, (u32, u32), Vec<u8>) {
    let (width, height) = random.pick(SIZES).unwrap_or((1, 1));
    match random.below(3) {
        0 => (100, (width, height), png_header(width, height)),
        1 => {
            let (width, height) = (width.min(8), height.min(8));
            (24, (width, height), vec![7; (width * height * 3) as usize])
        }
        _ => {
            let (width, height) = (width.min(8), height.min(8));
            (32, (width, height), vec![9; (width * height * 4) as usize])
        }
    }
}

/// A valid command of Kitty's graphics protocol.
fn kitty(random: &mut Random) -> Generated {
    let (format, (width, height), data) = image_data(random);
    let id = random.pick(&[0u32, 1, 2, 7, 4_294_967_295]).unwrap_or(0);
    let names = if random.one_in(3) {
        format!("I={}", 1 + random.below(3))
    } else {
        format!("i={id}")
    };
    let quiet = random.below(3);
    let placement = format!(
        "p={},c={},r={},x={},y={},w={},h={},X={},Y={},z={}",
        random.below(3),
        random.below(4),
        random.below(4),
        random.below(4),
        random.below(4),
        random.below(4),
        random.below(4),
        random.below(10),
        random.below(20),
        random.pick(&[-1_073_741_825, -1, 0, 5]).unwrap_or(0),
    );
    let compressed = random.one_in(4);
    let data = if compressed {
        miniz_oxide::deflate::compress_to_vec_zlib(&data, 1)
    } else {
        data
    };
    let transmit = format!(
        "f={format},s={width},v={height},{names},q={quiet}{}",
        if compressed { ",o=z" } else { "" }
    );
    let replied = names != "i=0" && quiet < 2;
    match random.below(9) {
        0 => Generated {
            bytes: command(&format!("a=t,{transmit}"), &data),
            rule: Rule::Valid,
        },
        1 => Generated {
            bytes: command(&format!("a=T,{transmit},{placement}"), &data),
            rule: Rule::Valid,
        },
        2 => Generated {
            bytes: command(&format!("a=T,{transmit},{placement},C=1"), &data),
            rule: Rule::CursorStays,
        },
        3 => Generated {
            bytes: command(&format!("a=p,{names},q={quiet},{placement}"), b""),
            rule: Rule::Valid,
        },
        4 => {
            let delete = random.pick(b"aAiInNcCpPqQxXyYzZrR").unwrap_or(b'a');
            let controls = format!(
                "a=d,d={},{names},x={},y={},z={}",
                char::from(delete),
                random.below(30),
                random.below(30),
                random.below(3),
            );
            Generated {
                bytes: command(&controls, b""),
                rule: Rule::Valid,
            }
        }
        5 => Generated {
            bytes: command(&format!("a=q,{transmit}"), &data),
            rule: Rule::Valid,
        },
        6 => {
            let unsupported = random
                .pick(&["t=s", "U=1", "P=3", "a=f", "a=a", "a=c"])
                .unwrap_or_default();
            let action = if unsupported.starts_with("a=") {
                ""
            } else {
                "a=T,"
            };
            // A small PNG, so the reply's error is the feature's and not the limit's.
            let transmit = format!("f=100,{names},q={quiet}");
            Generated {
                bytes: command(
                    &format!("{action}{transmit},{unsupported}"),
                    &png_header(3, 2),
                ),
                rule: Rule::Unsupported { replies: replied },
            }
        }
        7 => {
            // A transmission in chunks, with a later chunk after the first.
            let encoded = base64::encode(&data);
            let half = encoded.len() / 2 / 4 * 4;
            let mut bytes =
                format!("\x1b_Ga=T,{transmit},m=1;{}\x1b\\", &encoded[..half]).into_bytes();
            bytes.extend_from_slice(format!("\x1b_Gm=0;{}\x1b\\", &encoded[half..]).as_bytes());
            Generated {
                bytes,
                rule: Rule::Valid,
            }
        }
        _ => Generated {
            bytes: command(&format!("a=T,f=100,t=f,{names}"), b"/nowhere"),
            rule: Rule::Valid,
        },
    }
}

/// A valid sixel image.
fn sixel(random: &mut Random) -> Generated {
    let parameters = random
        .pick(&["", "0;1", "9;0;0", "0;2;8"])
        .unwrap_or_default();
    let raster = match random.below(3) {
        0 => String::new(),
        _ => format!("\"1;1;{};{}", random.below(50), random.below(50)),
    };
    let colors = format!(
        "#0;2;{};{};{}#{};1;{};{};{}",
        random.below(101),
        random.below(101),
        random.below(101),
        random.below(20),
        random.below(360),
        random.below(101),
        random.below(101),
    );
    let data: String = (0..random.below(30))
        .map(|_| match random.below(6) {
            0 => format!("!{}~", random.below(40)),
            1 => "-".to_string(),
            2 => "$".to_string(),
            3 => format!("#{}", random.below(1024)),
            _ => char::from(b'?' + random.below(64) as u8).to_string(),
        })
        .collect();
    Generated {
        bytes: format!("\x1bP{parameters}q{raster}{colors}{data}\x1b\\").into_bytes(),
        rule: Rule::Sixel,
    }
}

/// The arguments of an inline file: whether it shows, its width and height, and its shape.
fn inline_arguments(random: &mut Random) -> (bool, String) {
    let lengths = [
        "auto", "1", "3", "40", "10px", "300px", "50%", "100%", "250%",
    ];
    let inline = !random.one_in(5);
    let arguments = format!(
        "name=YS5wbmc=;size=10;inline={};width={};height={};preserveAspectRatio={}",
        u8::from(inline),
        random.pick(&lengths).unwrap_or_default(),
        random.pick(&lengths).unwrap_or_default(),
        random.below(2),
    );
    (inline, arguments)
}

/// A valid inline file of iTerm2, whole or in parts.
fn iterm(random: &mut Random) -> Generated {
    let (width, height) = random.pick(SIZES).unwrap_or((1, 1));
    let file = match random.below(3) {
        0 => png_header(width, height),
        1 => b"GIF89a\x02\0\x01\0\0\0\0\x2c\0\0\0\0\x02\0\x01\0\0\x02\x02\x44\x01\0\x3b".to_vec(),
        _ => b"not an image".to_vec(),
    };
    let (inline, arguments) = inline_arguments(random);
    let end = random.pick(&["\x07", "\x1b\\"]).unwrap_or_default();
    let contents = base64::encode(&file);
    let rule = if inline {
        Rule::Inline
    } else {
        Rule::InlineNothing
    };
    match random.below(4) {
        0 => Generated {
            bytes: format!("\x1b]1337;File={arguments}:{contents}{end}").into_bytes(),
            rule,
        },
        1 => {
            let half = contents.len() / 2;
            let bytes = format!(
                "\x1b]1337;MultipartFile={arguments}{end}\x1b]1337;FilePart={}{end}\
                 \x1b]1337;FilePart={}{end}\x1b]1337;FileEnd{end}",
                &contents[..half],
                &contents[half..],
            );
            Generated {
                bytes: bytes.into_bytes(),
                rule,
            }
        }
        2 => Generated {
            bytes: format!("\x1b]1337;FilePart={contents}{end}").into_bytes(),
            rule: Rule::Valid,
        },
        _ => Generated {
            bytes: format!("\x1b]1337;FileEnd{end}").into_bytes(),
            rule: Rule::Valid,
        },
    }
}

/// A valid command of the state of a shell host's terminal, as a program could print it.
fn state_command(random: &mut Random) -> Generated {
    let (width, height) = random.pick(SIZES).unwrap_or((1, 1));
    let key = random.below(4);
    let bytes = match random.below(3) {
        0 => format!(
            "\x1b_ruta-image;k={key},i={},I=0,f=100,s={width},v={height},P={};{}\x1b\\",
            random.below(3),
            random.below(2),
            base64::encode(&png_header(width, height)),
        ),
        1 => format!(
            "\x1b_ruta-placement;k={},j={key},p=0,z=0,c={},r={},x=0,y=0,w={width},h={height},\
             A={};0,0,{},{}\x1b\\",
            random.below(4),
            random.below(5),
            random.below(5),
            random.below(2),
            random.below(5),
            random.below(5),
        ),
        _ => format!(
            "\x1b_ruta-next;k={},j={}\x1b\\",
            random.below(10),
            random.below(10)
        ),
    };
    Generated {
        bytes: bytes.into_bytes(),
        rule: Rule::Valid,
    }
}

/// Text and control sequences between the commands, which move the cursor, scroll, and
/// switch screens.
fn text(random: &mut Random) -> Generated {
    let text = random
        .pick(&[
            "",
            "ab",
            "\r\n",
            "\x1b[H",
            "\x1b[5;18H",
            "\x1b[2J",
            "\x1b[?1049h",
            "\x1b[?1049l",
            "\x1b[?2026h",
            "\x1b[?2026l",
            "a long line of text that wraps",
            "\x1b[1;3r",
            "\x1b[r",
        ])
        .unwrap_or_default();
    Generated {
        bytes: text.as_bytes().to_vec(),
        rule: Rule::Valid,
    }
}

/// A generated command of any protocol, or text, changed three times in four.
fn generated(random: &mut Random) -> Generated {
    let valid = match random.below(5) {
        0 => kitty(random),
        1 => sixel(random),
        2 => iterm(random),
        3 => state_command(random),
        _ => text(random),
    };
    if random.one_in(4) {
        valid
    } else {
        Generated {
            bytes: near_valid(random, &valid.bytes),
            rule: Rule::Changed,
        }
    }
}

/// The bytes of decoded images that `images` holds, counted as the limit counts them.
fn decoded(images: &Images) -> usize {
    images
        .keys()
        .filter_map(|key| images.image(key))
        .map(Image::decoded_size)
        .sum()
}

/// Fails the test unless `replies` are replies of Kitty's protocol: `ESC _ G`, keys, a
/// message, `ESC \` and no other control character, so a reply can't start another sequence
/// in the program's input.
fn check_replies(replies: &[String], context: &str) {
    for reply in replies {
        let inner = reply
            .strip_prefix("\x1b_G")
            .and_then(|reply| reply.strip_suffix("\x1b\\"));
        assert!(
            inner.is_some_and(|inner| !inner.chars().any(char::is_control)),
            "{reply:?} is no reply of Kitty's protocol: {context}"
        );
    }
}

/// What a terminal held before a command, which its rule compares with what it holds after.
struct Before {
    placements: BTreeSet<PlacementKey>,
    cursor: (i32, usize),
    /// Whether the cursor waits at the right edge for the next character.
    wraps: bool,
    /// Whether a synchronized update holds output back, which the command lets out first, so
    /// the command starts where that output leaves the cursor.
    holds: bool,
}

impl Before {
    fn of(terminal: &Terminal) -> Before {
        let cursor = &terminal.term.grid().cursor;
        Before {
            placements: placement_keys(&terminal.images),
            cursor: terminal.cursor(),
            wraps: cursor.input_needs_wrap,
            holds: terminal.parser.sync_timeout().sync_timeout().is_some(),
        }
    }
}

/// The keys of the placements that `images` holds.
fn placement_keys(images: &Images) -> BTreeSet<PlacementKey> {
    images
        .graphics
        .store
        .placements()
        .map(|(key, _)| key)
        .collect()
}

/// The placements that `terminal` holds and didn't hold `before`.
fn new_placements<'a>(terminal: &'a Terminal, before: &Before) -> Vec<&'a Placement> {
    terminal
        .images
        .graphics
        .store
        .placements()
        .filter(|(key, _)| !before.placements.contains(key))
        .map(|(_, placement)| placement)
        .collect()
}

/// Fails the test unless the command `generated` kept its rule on `terminal`, which held
/// `before` before the command, with `replies` to it.
fn check_rule(
    generated: &Generated,
    terminal: &Terminal,
    before: &Before,
    replies: &[String],
    context: &str,
) {
    let rule = if before.holds {
        Rule::Changed
    } else {
        generated.rule
    };
    match rule {
        Rule::Changed | Rule::Valid => {}
        Rule::Unsupported { replies: named } => {
            assert_eq!(
                new_placements(terminal, before),
                [] as [&Placement; 0],
                "{context}"
            );
            assert_eq!(
                replies.iter().any(|reply| reply.contains(";EINVAL:")),
                named,
                "{replies:?}: {context}"
            );
        }
        Rule::CursorStays => {
            let (line, column) = before.cursor;
            let grid = terminal.term.grid();
            // A cursor that waits at the right edge moves to the next line before the image,
            // which scrolls the full line up one at the bottom of the scrolling region. The
            // scroll leaves a new line where the full line was, without the flag of the wrap.
            let scrolled = before.wraps
                && !new_placements(terminal, before).is_empty()
                && !grid[Line(line)][grid.last_column()]
                    .flags
                    .contains(Flags::WRAPLINE);
            let line = if scrolled { (line - 1).max(0) } else { line };
            assert_eq!(
                terminal.cursor(),
                (line, column),
                "the cursor moved: {context}"
            );
            assert_eq!(
                grid.cursor.input_needs_wrap, before.wraps,
                "the cursor stopped or started waiting: {context}"
            );
        }
        Rule::Sixel => {
            assert_eq!(replies, &[] as &[String], "{context}");
            let column = if before.wraps { 0 } else { before.cursor.1 };
            assert_eq!(
                terminal.cursor().1,
                column,
                "the cursor left the image's column: {context}"
            );
        }
        Rule::InlineNothing => {
            assert_eq!(replies, &[] as &[String], "{context}");
            assert_eq!(
                new_placements(terminal, before),
                [] as [&Placement; 0],
                "{context}"
            );
        }
        Rule::Inline => {
            assert_eq!(replies, &[] as &[String], "{context}");
            let columns = terminal.term.grid().columns();
            // A cursor that waits at the right edge moves to the next line first.
            let column = if before.wraps { 0 } else { before.cursor.1 };
            for placement in new_placements(terminal, before) {
                assert!(
                    placement.columns as usize <= columns - column,
                    "a placement of {} columns from column {column}: {context}",
                    placement.columns
                );
            }
        }
    }
}

#[test]
fn generated_image_commands_keep_the_rules_of_their_protocols_and_the_limit_of_64_mib() {
    let mut random = Random(0x3C6E_F372_FE94_F82B);
    // One terminal reads every case, so the limit holds across many images.
    let mut every_case = Terminal::new();
    for case in 0..testing::cases(150, 3_000) {
        let commands: Vec<Generated> = (0..=random.below(5))
            .map(|_| generated(&mut random))
            .collect();
        let mut terminal = Terminal::new();
        let mut replies = Vec::new();
        for (index, generated) in commands.iter().enumerate() {
            let context = format!("command {index} of case {case}: {:?}", generated.bytes);
            let before = Before::of(&terminal);
            let new = terminal.print(&generated.bytes);
            check_replies(&new, &context);
            check_rule(generated, &terminal, &before, &new, &context);
            assert!(decoded(&terminal.images) <= store::LIMIT, "{context}");
            check_replies(&every_case.print(&generated.bytes), &context);
            assert!(decoded(&every_case.images) <= store::LIMIT, "{context}");
            replies.extend(new);
        }
        let output: Vec<u8> = commands
            .iter()
            .flat_map(|generated| generated.bytes.clone())
            .collect();
        let mut split = Terminal::new();
        let split_replies: Vec<String> = reads(&mut random, &output)
            .into_iter()
            .flat_map(|read| split.print(read))
            .collect();
        let context = format!("case {case}: {output:?}");
        assert_eq!(split_replies, replies, "{context}");
        assert_eq!(split.images.state(), terminal.images.state(), "{context}");
        assert_eq!(split.cursor(), terminal.cursor(), "{context}");
    }
}

#[test]
fn a_window_makes_the_same_images_of_what_the_shell_host_sends_on_as_the_shell_host_made() {
    let mut random = Random(0xA54F_F53A_5F1D_36F1);
    for case in 0..testing::cases(150, 3_000) {
        let output: Vec<u8> = (0..=random.below(5))
            .flat_map(|_| generated(&mut random).bytes)
            .collect();
        let mut shell_host = Terminal::new();
        let mut window = Terminal::new();
        for read in reads(&mut random, &output) {
            let forward = shell_host
                .images
                .advance(
                    &mut shell_host.parser,
                    &mut shell_host.term,
                    read,
                    Forwarding::On,
                )
                .forward
                .expect("the shell host sends each read on")
                .into_owned();
            window.print(&forward);
        }
        let context = format!("case {case}: {output:?}");
        assert_eq!(
            window.images.state(),
            shell_host.images.state(),
            "{context}"
        );
        assert_eq!(window.cursor(), shell_host.cursor(), "{context}");
    }
}
