//! Decodes the sixel images that programs send as `ESC P <parameters> q <data> ESC \`, with
//! their color registers and raster attributes, into red, green, blue and alpha pixels, and
//! places them at the cursor (`docs/design.md`, Terminal features). This module is in the pure
//! core.

use std::sync::Arc;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::Term;

use super::Graphics;
use super::cells::Cursor;
use super::kitty::{self, Controls};
use super::store::{Format, Image, LIMIT};

/// The color registers of one image. xterm and foot have as many.
const REGISTERS: usize = 1024;
/// The pixel rows of a band of sixels, one per bit of a sixel character.
const BAND: u32 = 6;
/// The bytes of one pixel.
const PIXEL: usize = 4;
/// The first and last sixel characters. Each holds a column of six pixels in its six low
/// bits after `?` is taken away.
const FIRST_SIXEL: u8 = b'?';
const LAST_SIXEL: u8 = b'~';

/// The 16 colors of the VT340 that the first color registers hold until the image defines
/// them, in percent, as xterm sets them.
const VT340: [[u8; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];

/// alacritty's reply to the primary device attributes (DA1), which names no attribute.
const PLAIN_ATTRIBUTES: &str = "\x1b[?6c";
/// Ruta's reply to DA1. Programs look for attribute 4 to learn that a terminal draws sixel.
const SIXEL_ATTRIBUTES: &str = "\x1b[?6;4c";

/// The reply that a terminal sends a program in place of `reply`, the one its `Term` gives:
/// the same, but with attribute 4 in the reply to DA1.
pub(crate) fn with_sixel_attribute(reply: String) -> String {
    if reply == PLAIN_ATTRIBUTES {
        SIXEL_ATTRIBUTES.to_string()
    } else {
        reply
    }
}

/// The image that the DCS string `string` draws, without its `ESC P` and its end, or `None`
/// when the string isn't sixel, draws no pixel, or takes more than `limit` bytes decoded.
pub(crate) fn decode(string: &[u8], limit: usize) -> Option<Image> {
    let start = string
        .iter()
        .position(|&byte| !(byte.is_ascii_digit() || byte == b';'))?;
    if string[start] != b'q' {
        return None;
    }
    // The second parameter 1 leaves the pixels that no sixel sets clear. 0 and 2 give them
    // the background, the color of register 0.
    let clear = string[..start].split(|&byte| byte == b';').nth(1) == Some(b"1");
    let mut canvas = Canvas::new(limit);
    canvas.draw(&string[start + 1..])?;
    canvas.into_image(clear)
}

/// The pixels that a sixel image has drawn so far. A pixel with alpha 0 is one that no sixel
/// set.
// The decode runs on each image of a terminal's output, so it draws into one buffer in place.
struct Canvas {
    /// The size of `pixels`, which grows as the sixels reach further.
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    limit: usize,
    registers: Vec<[u8; 4]>,
    /// The register that the next sixels draw with.
    color: usize,
    /// The size that the raster attributes give.
    raster: (u32, u32),
    /// How far the sixels reach: past the last column and the last row of a set pixel.
    right: u32,
    bottom: u32,
}

impl Canvas {
    fn new(limit: usize) -> Canvas {
        let registers = (0..REGISTERS)
            .map(|register| {
                VT340
                    .get(register)
                    .map_or([0, 0, 0, 255], |&[red, green, blue]| {
                        opaque(percent(red), percent(green), percent(blue))
                    })
            })
            .collect();
        Canvas {
            width: 0,
            height: 0,
            pixels: Vec::new(),
            limit,
            registers,
            color: 0,
            raster: (0, 0),
            right: 0,
            bottom: 0,
        }
    }

    /// Draws the sixel data `data`, or gives `None` once the image passes the limit.
    fn draw(&mut self, data: &[u8]) -> Option<()> {
        let (mut x, mut band) = (0u32, 0u32);
        let mut at = 0;
        while at < data.len() {
            let byte = data[at];
            at += 1;
            match byte {
                b'"' => {
                    let (numbers, count, next) = numbers(data, at);
                    at = next;
                    if count >= 4 {
                        let [_, _, width, height, _] = numbers;
                        self.raster = (width, height);
                        self.grow(width, height.div_ceil(BAND).checked_mul(BAND)?)?;
                    }
                }
                b'#' => {
                    let (numbers, count, next) = numbers(data, at);
                    at = next;
                    let [register, space, a, b, c] = numbers;
                    self.color = (register as usize).min(REGISTERS - 1);
                    if count == 5
                        && let Some(color) = color(space, a, b, c)
                    {
                        self.registers[self.color] = color;
                    }
                }
                b'!' => {
                    let (count, next) = number(data, at);
                    let Some(&sixel) = data.get(next) else {
                        break;
                    };
                    at = next + 1;
                    if (FIRST_SIXEL..=LAST_SIXEL).contains(&sixel) {
                        self.sixel(x, band, sixel - FIRST_SIXEL, count.max(1))?;
                        x = x.saturating_add(count.max(1));
                    }
                }
                b'$' => x = 0,
                b'-' => {
                    x = 0;
                    band += 1;
                }
                FIRST_SIXEL..=LAST_SIXEL => {
                    self.sixel(x, band, byte - FIRST_SIXEL, 1)?;
                    x = x.saturating_add(1);
                }
                // Line ends and other bytes inside the data mean nothing.
                _ => {}
            }
        }
        Some(())
    }

    /// Sets the pixels of the `bits` of a sixel at `x` in `band`, `count` times side by side.
    fn sixel(&mut self, x: u32, band: u32, bits: u8, count: u32) -> Option<()> {
        let end = x.checked_add(count)?;
        self.right = self.right.max(end);
        if bits == 0 {
            return Some(());
        }
        let top = band.checked_mul(BAND)?;
        self.grow(end, top + BAND)?;
        // Bit 0 is the top row, so the highest set bit is the lowest row that the sixel sets.
        self.bottom = self.bottom.max(top + u8::BITS - bits.leading_zeros());
        let color = self.registers[self.color];
        for bit in (0..BAND).filter(|bit| bits & (1 << bit) != 0) {
            let row = ((top + bit) * self.width) as usize;
            let pixels = &mut self.pixels[(row + x as usize) * PIXEL..(row + end as usize) * PIXEL];
            pixels.as_chunks_mut::<PIXEL>().0.fill(color);
        }
        Some(())
    }

    /// Makes the buffer at least `width` by `height`, or gives `None` when that passes the
    /// limit.
    fn grow(&mut self, width: u32, height: u32) -> Option<()> {
        if width <= self.width && height <= self.height {
            return Some(());
        }
        let size = |width: u32, height: u32| {
            (width as usize)
                .checked_mul(height as usize)?
                .checked_mul(PIXEL)
                .filter(|&size| size <= self.limit)
        };
        let needed = (width.max(self.width), height.max(self.height));
        // A side that grows at least doubles, so an image without raster attributes takes a
        // few new buffers and not one per sixel. Near the limit it grows to what it needs.
        let doubled = |wanted: u32, old: u32| {
            if wanted > old {
                wanted.max(old.saturating_mul(2))
            } else {
                old
            }
        };
        let (new_width, new_height, size) = [
            (doubled(width, self.width), doubled(height, self.height)),
            needed,
        ]
        .into_iter()
        .find_map(|(width, height)| Some((width, height, size(width, height)?)))?;
        let mut pixels = vec![0; size];
        let old_row = self.width as usize * PIXEL;
        for (row, old) in self.pixels.chunks_exact(old_row.max(1)).enumerate() {
            let at = row * new_width as usize * PIXEL;
            pixels[at..at + old.len()].copy_from_slice(old);
        }
        self.pixels = pixels;
        self.width = new_width;
        self.height = new_height;
        Some(())
    }

    /// The image of the raster attributes' size, or larger where the sixels reach further.
    fn into_image(mut self, clear: bool) -> Option<Image> {
        let width = self.raster.0.max(self.right);
        let height = self.raster.1.max(self.bottom);
        if width == 0 || height == 0 {
            return None;
        }
        self.grow(width, height)?;
        let background = if clear { [0; 4] } else { self.registers[0] };
        let row = self.width as usize * PIXEL;
        let mut bytes = Vec::with_capacity(width as usize * height as usize * PIXEL);
        bytes.extend(
            self.pixels
                .chunks_exact(row)
                .take(height as usize)
                .flat_map(|row| row[..width as usize * PIXEL].as_chunks::<PIXEL>().0)
                .flat_map(|&pixel| if pixel[3] == 0 { background } else { pixel }),
        );
        Some(Image {
            format: Format::Rgba,
            width,
            height,
            bytes: Arc::from(bytes),
        })
    }
}

/// The color that a color definition gives: in HLS when `space` is 1, and in RGB when it is
/// 2, each in percent but the hue in degrees.
fn color(space: u32, a: u32, b: u32, c: u32) -> Option<[u8; 4]> {
    match space {
        1 => Some(hls(a, b, c)),
        2 => Some(opaque(percent_of(a), percent_of(b), percent_of(c))),
        _ => None,
    }
}

/// The color of DEC's HLS, whose hue 0 is blue, 120 red and 240 green. A hue past 360 degrees
/// turns round the circle again.
fn hls(hue: u32, lightness: u32, saturation: u32) -> [u8; 4] {
    let hue = ((hue % 360 + 240) % 360) as f32 / 60.;
    let lightness = lightness.min(100) as f32 / 100.;
    let saturation = saturation.min(100) as f32 / 100.;
    let chroma = (1. - (2. * lightness - 1.).abs()) * saturation;
    let second = chroma * (1. - (hue % 2. - 1.).abs());
    let (red, green, blue) = match hue as u32 {
        0 => (chroma, second, 0.),
        1 => (second, chroma, 0.),
        2 => (0., chroma, second),
        3 => (0., second, chroma),
        4 => (second, 0., chroma),
        _ => (chroma, 0., second),
    };
    let lowest = lightness - chroma / 2.;
    let byte = |value: f32| ((value + lowest) * 255.).round().clamp(0., 255.) as u8;
    [byte(red), byte(green), byte(blue), 255]
}

fn opaque(red: u8, green: u8, blue: u8) -> [u8; 4] {
    [red, green, blue, 255]
}

/// A byte of color from a percent.
fn percent(value: u8) -> u8 {
    percent_of(u32::from(value))
}

fn percent_of(value: u32) -> u8 {
    ((value.min(100) * 255 + 50) / 100) as u8
}

/// The decimal number at `data[at..]`, 0 when there is none, and where it ends.
fn number(data: &[u8], at: usize) -> (u32, usize) {
    let digits = data[at..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let value = data[at..at + digits].iter().fold(0u32, |value, &digit| {
        value
            .saturating_mul(10)
            .saturating_add(u32::from(digit - b'0'))
    });
    (value, at + digits)
}

/// The first five numbers split by `;` at `data[at..]`, with 0 for the missing ones, how many
/// there are, and where they end. Color definitions and raster attributes have at most five.
fn numbers(data: &[u8], at: usize) -> ([u32; 5], usize, usize) {
    let mut values = [0; 5];
    let (mut count, mut at) = (0, at);
    loop {
        let (value, end) = number(data, at);
        if let Some(slot) = values.get_mut(count) {
            *slot = value;
        }
        count += 1;
        if data.get(end) != Some(&b';') {
            return (values, count, end);
        }
        at = end + 1;
    }
}

impl Graphics {
    /// Places the sixel image of the DCS string `string` at the cursor, and moves the cursor
    /// below it, as sixel scrolling mode does. vte runs no DCS string (`docs/facts.md`), so a
    /// string that isn't sixel changes nothing.
    pub(super) fn run_sixel<L: EventListener>(&mut self, term: &mut Term<L>, string: &[u8]) {
        let Some(image) = decode(string, LIMIT) else {
            return;
        };
        let cell = self.cell;
        self.show_at_cursor(
            term,
            image,
            // Without Kitty's controls, a placement draws the image at its own size.
            |image, key, screen| {
                kitty::placement(&Controls::default(), image, key, cell, screen).ok()
            },
            Cursor::Below,
        );
    }
}
