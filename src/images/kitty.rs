//! Kitty's graphics protocol: the control data of a command, the image that its data holds,
//! where a placement draws it, and the replies. This module is in the pure core.

use std::path::PathBuf;
use std::sync::Arc;

use super::base64;
use super::cells::Cursor;
use super::store::{Drawn, Format, Image, LIMIT, Placement, Screen, Source};

/// The control data of a command, `G<key>=<value>,…` before the `;` of its data, with the
/// protocol's defaults for the keys it leaves out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Controls {
    /// `a`: transmit (`t`), transmit and display (`T`), put (`p`), delete (`d`), query (`q`),
    /// or an action of animation.
    pub(crate) action: u8,
    /// `q`: 1 keeps the `OK` replies back, and 2 the errors too.
    pub(crate) quiet: u32,
    /// `f`: 24 and 32 for raw pixels, 100 for PNG.
    pub(crate) format: u32,
    /// `t`: direct (`d`), file (`f`), temporary file (`t`) or shared memory (`s`).
    pub(crate) medium: u8,
    /// `o`: `z` when the data is compressed with zlib.
    pub(crate) compression: Option<u8>,
    /// `s` and `v`: the size of raw pixels.
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// `S` and `O`: how much of a file to read, and from where.
    pub(crate) size: u32,
    pub(crate) offset: u32,
    /// `i`, `I` and `p`.
    pub(crate) id: u32,
    pub(crate) number: u32,
    pub(crate) placement: u32,
    /// `m=1`: more chunks of the data follow.
    pub(crate) more: bool,
    /// `x`, `y`, `w` and `h`: the source rectangle, and the cell or the ids that a delete
    /// names.
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) w: u32,
    pub(crate) h: u32,
    /// `X` and `Y`: the offset in pixels inside the first character cell.
    pub(crate) x_offset: u32,
    pub(crate) y_offset: u32,
    /// `c` and `r`: the size in character cells.
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    /// `C`: 1 leaves the cursor where it is.
    pub(crate) cursor: Cursor,
    /// `U`: 1 asks for a placement for Unicode placeholders.
    pub(crate) unicode: u32,
    pub(crate) z: i32,
    /// `P`: the image that a relative placement hangs from.
    pub(crate) parent: u32,
    /// `d`: what a delete deletes.
    pub(crate) delete: u8,
}

impl Default for Controls {
    fn default() -> Controls {
        Controls {
            action: b't',
            quiet: 0,
            format: 32,
            medium: b'd',
            compression: None,
            width: 0,
            height: 0,
            size: 0,
            offset: 0,
            id: 0,
            number: 0,
            placement: 0,
            more: false,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            x_offset: 0,
            y_offset: 0,
            columns: 0,
            rows: 0,
            cursor: Cursor::Moves,
            unicode: 0,
            z: 0,
            parent: 0,
            delete: b'a',
        }
    }
}

/// The keys and values of control data, `k=v` split by commas. A value is a number or a
/// letter.
pub(crate) fn pairs(text: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    text.split(|&byte| byte == b',')
        .filter_map(|pair| match pair {
            [key, b'=', value @ ..] => Some((*key, value)),
            _ => None,
        })
}

/// A value as a number.
pub(crate) fn number(value: &[u8]) -> Option<i64> {
    std::str::from_utf8(value).ok()?.parse().ok()
}

impl Controls {
    /// The control data of `text`. A key that the protocol doesn't have, or a value that isn't
    /// one, is skipped.
    pub(crate) fn parse(text: &[u8]) -> Controls {
        pairs(text).fold(Controls::default(), |controls, (key, value)| {
            let letter = value.first().copied().unwrap_or(0);
            let unsigned = number(value)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            match key {
                b'a' => Controls {
                    action: letter,
                    ..controls
                },
                b'q' => Controls {
                    quiet: unsigned,
                    ..controls
                },
                b'f' => Controls {
                    format: unsigned,
                    ..controls
                },
                b't' => Controls {
                    medium: letter,
                    ..controls
                },
                b'o' => Controls {
                    compression: Some(letter),
                    ..controls
                },
                b's' => Controls {
                    width: unsigned,
                    ..controls
                },
                b'v' => Controls {
                    height: unsigned,
                    ..controls
                },
                b'S' => Controls {
                    size: unsigned,
                    ..controls
                },
                b'O' => Controls {
                    offset: unsigned,
                    ..controls
                },
                b'i' => Controls {
                    id: unsigned,
                    ..controls
                },
                b'I' => Controls {
                    number: unsigned,
                    ..controls
                },
                b'p' => Controls {
                    placement: unsigned,
                    ..controls
                },
                b'm' => Controls {
                    more: unsigned == 1,
                    ..controls
                },
                b'x' => Controls {
                    x: unsigned,
                    ..controls
                },
                b'y' => Controls {
                    y: unsigned,
                    ..controls
                },
                b'w' => Controls {
                    w: unsigned,
                    ..controls
                },
                b'h' => Controls {
                    h: unsigned,
                    ..controls
                },
                b'X' => Controls {
                    x_offset: unsigned,
                    ..controls
                },
                b'Y' => Controls {
                    y_offset: unsigned,
                    ..controls
                },
                b'c' => Controls {
                    columns: unsigned,
                    ..controls
                },
                b'r' => Controls {
                    rows: unsigned,
                    ..controls
                },
                b'C' => Controls {
                    cursor: if unsigned == 1 {
                        Cursor::Stays
                    } else {
                        Cursor::Moves
                    },
                    ..controls
                },
                b'U' => Controls {
                    unicode: unsigned,
                    ..controls
                },
                b'z' => Controls {
                    z: number(value)
                        .and_then(|z| i32::try_from(z).ok())
                        .unwrap_or(0),
                    ..controls
                },
                b'P' => Controls {
                    parent: unsigned,
                    ..controls
                },
                b'd' => Controls {
                    delete: letter,
                    ..controls
                },
                _ => controls,
            }
        })
    }
}

/// An error of the protocol: its code, such as `ENOENT`, and a message for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Error {
    pub(crate) code: &'static str,
    pub(crate) message: &'static str,
}

impl Error {
    pub(crate) const fn new(code: &'static str, message: &'static str) -> Error {
        Error { code, message }
    }
}

pub(crate) const NO_IMAGE: Error = Error::new("ENOENT", "no image with this id or number");
pub(crate) const BAD_FILE: Error = Error::new("EBADF", "Failed to read image file");
const NO_SHARED_MEMORY: Error = Error::new("EINVAL", "shared memory is not supported");
pub(crate) const BAD_BASE64: Error = Error::new("EINVAL", "the data is not base64");
const BAD_ZLIB: Error = Error::new("EINVAL", "the data does not inflate with zlib");
const BAD_FORMAT: Error = Error::new("EINVAL", "the format is not 24, 32 or 100");
const BAD_PNG: Error = Error::new("EBADPNG", "the data is not a PNG file");
const NO_SIZE: Error = Error::new("EINVAL", "raw pixels need the width s and the height v");
const SHORT_DATA: Error = Error::new("ENODATA", "Insufficient image data");
pub(crate) const TOO_BIG: Error =
    Error::new("EFBIG", "the image is larger than the limit of 64 MiB");
const EMPTY_SOURCE: Error = Error::new("EINVAL", "the source rectangle is empty");
const ID_AND_NUMBER: Error = Error::new("EINVAL", "an id and a number together");
pub(crate) const NO_ANIMATION: Error = Error::new("EINVAL", "animation is not supported");
pub(crate) const NO_PLACEHOLDERS: Error =
    Error::new("EINVAL", "Unicode placeholders are not supported");
pub(crate) const NO_RELATIVE: Error = Error::new("EINVAL", "relative placements are not supported");
pub(crate) const UNKNOWN_ACTION: Error = Error::new("EINVAL", "unknown action");

/// A file that a transmission names, for the shell host to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileRequest {
    pub(crate) path: PathBuf,
    /// A temporary file (`t=t`), which the terminal deletes after reading.
    pub(crate) temporary: bool,
    pub(crate) offset: u64,
    /// How many bytes to read, or 0 for the rest of the file.
    pub(crate) size: u64,
}

/// What the data of a transmission names: its bytes, or a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Data {
    Direct(Vec<u8>),
    File(FileRequest),
}

/// What the data of `controls` holds.
///
/// # Errors
///
/// Returns the protocol's error for shared memory and for data that isn't base64.
pub(crate) fn data(controls: &Controls, text: &[u8]) -> Result<Data, Error> {
    let bytes = base64::decode(text).ok_or(BAD_BASE64)?;
    match controls.medium {
        b'f' | b't' => {
            let path = String::from_utf8(bytes).map_err(|_| BAD_FILE)?;
            Ok(Data::File(FileRequest {
                path: PathBuf::from(path),
                temporary: controls.medium == b't',
                offset: u64::from(controls.offset),
                size: u64::from(controls.size),
            }))
        }
        b's' => Err(NO_SHARED_MEMORY),
        _ => Ok(Data::Direct(bytes)),
    }
}

/// The control data of `text` with a direct medium in place of a file, for the data that the
/// shell host read from the file.
pub(crate) fn as_direct(text: &[u8], data: &[u8]) -> Vec<u8> {
    let kept: Vec<&[u8]> = text
        .split(|&byte| byte == b',')
        .filter(|pair| !matches!(pair, [b't' | b'S' | b'O', b'=', ..]))
        .collect();
    let mut command = b"G".to_vec();
    command.extend_from_slice(&kept.join(&b','));
    if !kept.is_empty() {
        command.push(b',');
    }
    command.extend_from_slice(b"t=d;");
    command.extend_from_slice(base64::encode(data).as_bytes());
    command
}

/// The image that `bytes` holds in the format of `controls`.
///
/// # Errors
///
/// Returns the protocol's error for data that doesn't inflate, isn't a PNG file or holds too
/// few pixels, for an unknown format, and for an image over the limit.
pub(crate) fn image(controls: &Controls, bytes: Vec<u8>) -> Result<Image, Error> {
    let bytes = if controls.compression == Some(b'z') {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes, LIMIT)
            .map_err(|_| BAD_ZLIB)?
    } else {
        bytes
    };
    let (format, width, height, bytes) = match controls.format {
        100 => {
            let (width, height) = png_size(&bytes).ok_or(BAD_PNG)?;
            (Format::Png, width, height, bytes)
        }
        24 | 32 => {
            let (format, depth) = if controls.format == 24 {
                (Format::Rgb, 3)
            } else {
                (Format::Rgba, 4)
            };
            if controls.width == 0 || controls.height == 0 {
                return Err(NO_SIZE);
            }
            let length = controls.width as usize * controls.height as usize * depth;
            if length > LIMIT {
                return Err(TOO_BIG);
            }
            if bytes.len() < length {
                return Err(SHORT_DATA);
            }
            let mut bytes = bytes;
            bytes.truncate(length);
            (format, controls.width, controls.height, bytes)
        }
        _ => return Err(BAD_FORMAT),
    };
    let image = Image {
        format,
        width,
        height,
        bytes: Arc::from(bytes),
    };
    if image.decoded_size() > LIMIT {
        return Err(TOO_BIG);
    }
    Ok(image)
}

/// The width and height in a PNG file's header.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let header = bytes.strip_prefix(SIGNATURE)?.get(4..16)?;
    let (kind, size) = header.split_at(4);
    if kind != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(size[..4].try_into().ok()?);
    let height = u32::from_be_bytes(size[4..].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

/// The size of a character cell in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellSize {
    pub(crate) width: u16,
    pub(crate) height: u16,
}

/// Where a placement of `image` with `controls` draws it, on character cells of `cell`.
/// Without `c` and `r` the image keeps its own size. With one of them the image fills it, and
/// the other follows the image's shape. With both, the image is as large as fits in them,
/// in their middle, as Kitty letterboxes it.
///
/// # Errors
///
/// Returns the protocol's error when the source rectangle holds no pixel.
pub(crate) fn placement(
    controls: &Controls,
    image: &Image,
    image_key: super::store::ImageKey,
    cell: CellSize,
    screen: Screen,
) -> Result<Placement, Error> {
    let x = controls.x.min(image.width);
    let y = controls.y.min(image.height);
    let source = Source {
        x,
        y,
        width: match controls.w {
            0 => image.width - x,
            w => w.min(image.width - x),
        },
        height: match controls.h {
            0 => image.height - y,
            h => h.min(image.height - y),
        },
    };
    if source.width == 0 || source.height == 0 {
        return Err(EMPTY_SOURCE);
    }
    let cell_width = f32::from(cell.width.max(1));
    let cell_height = f32::from(cell.height.max(1));
    let x_offset = (controls.x_offset as f32).min(cell_width - 1.);
    let y_offset = (controls.y_offset as f32).min(cell_height - 1.);
    let (source_width, source_height) = (source.width as f32, source.height as f32);
    let cells = |pixels: f32, cell: f32| ((pixels / cell).ceil() as u32).max(1);
    let (columns, rows, width, height, left, top) = match (controls.columns, controls.rows) {
        (0, 0) => (
            cells(source_width + x_offset, cell_width),
            cells(source_height + y_offset, cell_height),
            source_width,
            source_height,
            0.,
            0.,
        ),
        (columns, 0) => {
            let width = (columns as f32 * cell_width - x_offset).max(1.);
            let height = width * source_height / source_width;
            (
                columns,
                cells(height + y_offset, cell_height),
                width,
                height,
                0.,
                0.,
            )
        }
        (0, rows) => {
            let height = (rows as f32 * cell_height - y_offset).max(1.);
            let width = height * source_width / source_height;
            (
                cells(width + x_offset, cell_width),
                rows,
                width,
                height,
                0.,
                0.,
            )
        }
        (columns, rows) => {
            let room_width = (columns as f32 * cell_width - x_offset).max(1.);
            let room_height = (rows as f32 * cell_height - y_offset).max(1.);
            let scale = (room_width / source_width).min(room_height / source_height);
            let (width, height) = (source_width * scale, source_height * scale);
            (
                columns,
                rows,
                width,
                height,
                (room_width - width) / 2.,
                (room_height - height) / 2.,
            )
        }
    };
    Ok(Placement {
        image: image_key,
        id: (controls.placement != 0).then_some(controls.placement),
        z: controls.z,
        columns,
        rows,
        source,
        drawn: Drawn {
            left: (x_offset + left) / cell_width,
            top: (y_offset + top) / cell_height,
            width: width / cell_width,
            height: height / cell_height,
        },
        screen,
    })
}

/// The reply to a command of `controls` with `outcome`, or `None` when the program asked for
/// none: a command without an id or a number gets none, and `q` keeps them back. `id` is the
/// image's id, which the store gives an image that the program named only by its number.
pub(crate) fn reply(
    controls: &Controls,
    id: Option<u32>,
    outcome: Result<(), Error>,
) -> Option<String> {
    if controls.id == 0 && controls.number == 0 {
        return None;
    }
    let quiet = match outcome {
        Ok(()) => controls.quiet >= 1,
        Err(_) => controls.quiet >= 2,
    };
    if quiet {
        return None;
    }
    let mut reply = String::from("\x1b_G");
    let mut keys = Vec::with_capacity(3);
    if let Some(id) = id.or((controls.id != 0).then_some(controls.id)) {
        keys.push(format!("i={id}"));
    }
    if controls.number != 0 {
        keys.push(format!("I={}", controls.number));
    }
    if controls.placement != 0 && matches!(controls.action, b'T' | b'p') {
        keys.push(format!("p={}", controls.placement));
    }
    reply.push_str(&keys.join(","));
    reply.push(';');
    match outcome {
        Ok(()) => reply.push_str("OK"),
        Err(error) => {
            reply.push_str(error.code);
            reply.push(':');
            reply.push_str(error.message);
        }
    }
    reply.push_str("\x1b\\");
    Some(reply)
}

/// Whether `controls` names an image both by its id and its number, which the protocol
/// forbids.
///
/// # Errors
///
/// Returns the protocol's error for both.
pub(crate) fn check_names(controls: &Controls) -> Result<(), Error> {
    if controls.id != 0 && controls.number != 0 {
        Err(ID_AND_NUMBER)
    } else {
        Ok(())
    }
}
