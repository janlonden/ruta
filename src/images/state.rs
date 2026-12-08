//! The state of the images of a shell host's terminal: Ruta's own commands that rebuild them
//! in a window that connects, and their reading there. This module is in the pure core.

use std::fmt::Write as _;

use super::store::{
    Drawn, Format, Image, ImageKey, Placement, PlacementKey, Screen, Source, Stored,
};
use super::{Graphics, Images, base64, kitty};

impl Images {
    /// The commands of Ruta's own that rebuild these images in the window that connects, which
    /// go before the rest of the state of the shell host's terminal.
    pub(crate) fn state(&self) -> Vec<u8> {
        let store = &self.graphics.store;
        let mut state = String::new();
        for (key, stored) in store.images() {
            let image = &stored.image;
            let format = image.format.code();
            // Writing into a `String` can't fail.
            let _ = write!(
                state,
                "\x1b_ruta-image;k={},i={},I={},f={format},s={},v={},P={};",
                key.0,
                stored.id.unwrap_or(0),
                stored.number.unwrap_or(0),
                image.width,
                image.height,
                u8::from(stored.placed),
            );
            state.push_str(&base64::encode(&image.bytes));
            state.push_str("\x1b\\");
        }
        for (key, placement) in store.placements() {
            let Drawn {
                left,
                top,
                width,
                height,
            } = placement.drawn;
            let _ = write!(
                state,
                "\x1b_ruta-placement;k={},j={},p={},z={},c={},r={},x={},y={},w={},h={},A={};\
                 {left},{top},{width},{height}\x1b\\",
                key.0,
                placement.image.0,
                placement.id.unwrap_or(0),
                placement.z,
                placement.columns,
                placement.rows,
                placement.source.x,
                placement.source.y,
                placement.source.width,
                placement.source.height,
                u8::from(placement.screen == Screen::Alternate),
            );
        }
        let (image, placement) = store.next_keys();
        let _ = write!(state, "\x1b_ruta-next;k={image},j={placement}\x1b\\");
        state.into_bytes()
    }
}

impl Graphics {
    /// Takes one of the commands of `Images::state`.
    pub(super) fn restore(&mut self, string: &[u8]) {
        let Some(at) = string.iter().position(|&byte| byte == b';') else {
            return;
        };
        let (name, rest) = (&string[..at], &string[at + 1..]);
        let (text, data) = match rest.iter().position(|&byte| byte == b';') {
            Some(at) => (&rest[..at], &rest[at + 1..]),
            None => (rest, &[][..]),
        };
        let value = |key: u8| {
            kitty::pairs(text)
                .find(|&(found, _)| found == key)
                .and_then(|(_, value)| kitty::number(value))
                .unwrap_or(0)
        };
        let unsigned = |key: u8| u32::try_from(value(key)).unwrap_or(0);
        let named = |key: u8| Some(unsigned(key)).filter(|&value| value != 0);
        match name {
            b"ruta-image" => {
                let format = u32::try_from(value(b'f'))
                    .ok()
                    .and_then(Format::of_code)
                    .unwrap_or(Format::Rgba);
                let Some(bytes) = base64::decode(data) else {
                    return;
                };
                self.store.restore_image(
                    ImageKey(unsigned(b'k')),
                    Stored {
                        image: Image {
                            format,
                            width: unsigned(b's'),
                            height: unsigned(b'v'),
                            bytes: bytes.into(),
                        },
                        id: named(b'i'),
                        number: named(b'I'),
                        placed: value(b'P') == 1,
                    },
                );
            }
            b"ruta-placement" => {
                let drawn: Vec<f32> = data
                    .split(|&byte| byte == b',')
                    .filter_map(|number| std::str::from_utf8(number).ok()?.parse().ok())
                    .collect();
                let [left, top, width, height] = drawn[..] else {
                    return;
                };
                self.store.restore_placement(
                    PlacementKey(unsigned(b'k')),
                    Placement {
                        image: ImageKey(unsigned(b'j')),
                        id: named(b'p'),
                        z: i32::try_from(value(b'z')).unwrap_or(0),
                        columns: unsigned(b'c'),
                        rows: unsigned(b'r'),
                        source: Source {
                            x: unsigned(b'x'),
                            y: unsigned(b'y'),
                            width: unsigned(b'w'),
                            height: unsigned(b'h'),
                        },
                        drawn: Drawn {
                            left,
                            top,
                            width,
                            height,
                        },
                        screen: if value(b'A') == 1 {
                            Screen::Alternate
                        } else {
                            Screen::Normal
                        },
                    },
                );
            }
            b"ruta-next" => self.store.restore_next(unsigned(b'k'), unsigned(b'j')),
            _ => return,
        }
        self.version += 1;
    }
}
