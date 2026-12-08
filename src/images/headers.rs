//! What the headers of PNG, JPEG and GIF files say before the window decodes them: the size of
//! the image, and the end of a GIF's first frame. The store's limit counts the size, and a
//! placement draws in it. This module is in the pure core.

/// The width and height in a PNG file's header.
pub(crate) fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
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

/// The width and height of a JPEG file as it shows: those of its start of frame, swapped when
/// its Exif orientation turns the image a quarter, because GPUI's decode turns it.
pub(crate) fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut turned = false;
    loop {
        let [0xff, marker, ..] = *rest else {
            return None;
        };
        match marker {
            // A fill byte before a marker.
            0xff => rest = &rest[1..],
            // Markers without a length.
            0x01 | 0xd0..=0xd7 => rest = &rest[2..],
            // The image data or the end comes before a start of frame.
            0xd9 | 0xda => return None,
            _ => {
                let length = usize::from(u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?]));
                let segment = rest.get(4..2 + length)?;
                match marker {
                    0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                        let &[height_high, height_low, width_high, width_low] =
                            segment.get(1..5)?
                        else {
                            return None;
                        };
                        let height = u32::from(u16::from_be_bytes([height_high, height_low]));
                        let width = u32::from(u16::from_be_bytes([width_high, width_low]));
                        if width == 0 || height == 0 {
                            return None;
                        }
                        return Some(if turned {
                            (height, width)
                        } else {
                            (width, height)
                        });
                    }
                    0xe1 => {
                        if let Some(exif) = segment.strip_prefix(b"Exif\0\0") {
                            turned = exif_orientation(exif).is_some_and(|value| value >= 5);
                        }
                    }
                    _ => {}
                }
                rest = &rest[2 + length..];
            }
        }
    }
}

/// The orientation tag of the first image directory of Exif data: 1 to 8, where 5 to 8 turn
/// the image a quarter.
fn exif_orientation(tiff: &[u8]) -> Option<u16> {
    const ORIENTATION: u16 = 0x0112;
    let big_endian = match tiff.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let u16_at = |at: usize| {
        let bytes = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    };
    let u32_at = |at: usize| {
        let bytes: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if big_endian {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    };
    let directory = usize::try_from(u32_at(4)?).ok()?;
    let entries = usize::from(u16_at(directory)?);
    (0..entries)
        .map(|index| directory + 2 + index * 12)
        .find(|&entry| u16_at(entry) == Some(ORIENTATION))
        .and_then(|entry| u16_at(entry + 8))
}

/// The width and height in a GIF file's logical screen, which each of its frames fills.
pub(crate) fn gif_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !matches!(bytes.get(..6)?, b"GIF87a" | b"GIF89a") {
        return None;
    }
    let width = u32::from(u16::from_le_bytes([*bytes.get(6)?, *bytes.get(7)?]));
    let height = u32::from(u16::from_le_bytes([*bytes.get(8)?, *bytes.get(9)?]));
    (width > 0 && height > 0).then_some((width, height))
}

/// The GIF file cut after its first frame, with the trailer that ends a file, so the window
/// decodes one frame and no animation (`docs/design.md`, Terminal features). `None` when the
/// file has no whole frame.
pub(crate) fn first_gif_frame(bytes: &[u8]) -> Option<Vec<u8>> {
    const HEADER: usize = 13;
    const EXTENSION: u8 = 0x21;
    const IMAGE: u8 = 0x2c;
    const TRAILER: u8 = 0x3b;
    let color_table = |flags: u8| {
        if flags & 0x80 == 0 {
            0
        } else {
            3 << ((flags & 7) + 1)
        }
    };
    let mut at = HEADER + color_table(*bytes.get(10)?);
    loop {
        match *bytes.get(at)? {
            EXTENSION => at = after_blocks(bytes, at + 2)?,
            IMAGE => {
                let flags = *bytes.get(at + 9)?;
                // The descriptor, the local color table and the size of the first LZW code.
                let data = at + 10 + color_table(flags) + 1;
                let end = after_blocks(bytes, data)?;
                let mut frame = Vec::with_capacity(end + 1);
                frame.extend_from_slice(&bytes[..end]);
                frame.push(TRAILER);
                return Some(frame);
            }
            _ => return None,
        }
    }
}

/// Where the data blocks from `at` end: after the empty block that ends them.
fn after_blocks(bytes: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let length = usize::from(*bytes.get(at)?);
        at += 1 + length;
        if length == 0 {
            return (at <= bytes.len()).then_some(at);
        }
    }
}
