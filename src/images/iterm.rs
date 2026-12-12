//! iTerm2's inline files, `ESC ] 1337 ; File = <arguments> : <base64> BEL` and the multipart
//! files that `MultipartFile`, `FilePart` and `FileEnd` send: their arguments, the image that a
//! file holds, where it draws, and the run of the commands on a terminal's images
//! (`docs/design.md`, Terminal features). The sizes follow iTerm2's `VT100InlineImageHelper`.
//! This module is in the pure core.

use std::sync::Arc;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;

use super::cells::{self, Cursor};
use super::kitty::CellSize;
use super::store::{Drawn, Format, Image, ImageKey, Placement, Screen, Source};
use super::{Graphics, Multipart, base64, headers, state};

/// An OSC 1337 command that carries an inline file or a part of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command<'a> {
    /// `File=`, a whole file.
    File(InlineFile<'a>),
    /// `MultipartFile=`, the arguments of a file whose contents follow in parts.
    MultipartFile(&'a [u8]),
    /// `FilePart=`, the next part of the contents in base64.
    FilePart(&'a [u8]),
    /// `FileEnd`, the end of a multipart file.
    FileEnd,
}

impl Command<'_> {
    /// The command of the OSC string `string`, or `None` for an OSC that is none of them.
    pub(crate) fn parse(string: &[u8]) -> Option<Command<'_>> {
        let command = string.strip_prefix(b"1337;")?;
        if let Some(file) = command.strip_prefix(b"File=") {
            InlineFile::parse(file).map(Command::File)
        } else if let Some(arguments) = command.strip_prefix(b"MultipartFile=") {
            Some(Command::MultipartFile(arguments))
        } else if let Some(part) = command.strip_prefix(b"FilePart=") {
            Some(Command::FilePart(part))
        } else {
            (command == b"FileEnd").then_some(Command::FileEnd)
        }
    }
}

/// A width or a height that an inline file asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Length {
    /// The image's own size, or the size that keeps its shape next to the other length.
    Auto,
    Cells(u32),
    Pixels(u32),
    /// A percent of the terminal's width or height.
    Percent(u32),
}

impl Length {
    /// The length of `value`: `N`, `Npx`, `N%` or `auto`. A value that is none of them is
    /// `Auto`.
    fn parse(value: &[u8]) -> Length {
        let number =
            |digits: &[u8]| -> Option<u32> { std::str::from_utf8(digits).ok()?.parse().ok() };
        let length = if let Some(digits) = value.strip_suffix(b"px") {
            number(digits).map(Length::Pixels)
        } else if let Some(digits) = value.strip_suffix(b"%") {
            number(digits).map(Length::Percent)
        } else {
            number(value).map(Length::Cells)
        };
        length.unwrap_or(Length::Auto)
    }
}

/// The arguments of an inline file and its contents in base64.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineFile<'a> {
    /// `inline=1` shows the file. Without it, the file is a download, which draws nothing.
    pub(crate) inline: bool,
    pub(crate) width: Length,
    pub(crate) height: Length,
    /// `preserveAspectRatio=0` stretches the image to the width and the height.
    pub(crate) preserve_aspect_ratio: bool,
    pub(crate) contents: &'a [u8],
}

impl InlineFile<'_> {
    /// The inline file of `command`, the bytes after `File=`: arguments, a colon, and the
    /// contents. `None` without the colon.
    fn parse(command: &[u8]) -> Option<InlineFile<'_>> {
        let colon = command.iter().position(|&byte| byte == b':')?;
        Some(InlineFile::of(&command[..colon], &command[colon + 1..]))
    }

    /// The inline file of `arguments`, `key=value` split by semicolons, and `contents`.
    pub(crate) fn of<'a>(arguments: &[u8], contents: &'a [u8]) -> InlineFile<'a> {
        let file = InlineFile {
            inline: false,
            width: Length::Auto,
            height: Length::Auto,
            preserve_aspect_ratio: true,
            contents,
        };
        arguments
            .split(|&byte| byte == b';')
            .filter_map(|pair| {
                let at = pair.iter().position(|&byte| byte == b'=')?;
                Some((&pair[..at], &pair[at + 1..]))
            })
            .fold(file, |file, (key, value)| match key {
                b"inline" => InlineFile {
                    inline: value == b"1",
                    ..file
                },
                b"width" => InlineFile {
                    width: Length::parse(value),
                    ..file
                },
                b"height" => InlineFile {
                    height: Length::parse(value),
                    ..file
                },
                b"preserveAspectRatio" => InlineFile {
                    preserve_aspect_ratio: value != b"0",
                    ..file
                },
                _ => file,
            })
    }
}

/// The image that the bytes of a file hold: a PNG, JPEG or GIF file, the GIF cut to its first
/// frame. `None` for any other file.
pub(crate) fn image(bytes: Vec<u8>) -> Option<Image> {
    let (format, (width, height), bytes) = if let Some(size) = headers::png_size(&bytes) {
        (Format::Png, size, bytes)
    } else if let Some(size) = headers::jpeg_size(&bytes) {
        (Format::Jpeg, size, bytes)
    } else {
        let size = headers::gif_size(&bytes)?;
        (Format::Gif, size, headers::first_gif_frame(&bytes)?)
    };
    Some(Image {
        format,
        width,
        height,
        bytes: Arc::from(bytes),
    })
}

/// The room on the terminal's screen for a placement at the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Room {
    /// The terminal's columns and lines, which percents count from.
    pub(crate) columns: u32,
    pub(crate) lines: u32,
    /// The cursor's column.
    pub(crate) column: u32,
}

/// Where `file` draws `image`, the image `key`, on character cells of `cell`. A placement
/// wider than the columns from the cursor to the right edge shrinks to them, with its height
/// in proportion. The image sits in the placement's top left corner: as large as fits with its
/// shape kept, or stretched to the width and the height with `preserveAspectRatio=0`.
pub(crate) fn placement(
    file: &InlineFile,
    image: &Image,
    key: ImageKey,
    cell: CellSize,
    room: Room,
    screen: Screen,
) -> Placement {
    let cell_width = f32::from(cell.width.max(1));
    let cell_height = f32::from(cell.height.max(1));
    let (image_width, image_height) = (image.width as f32, image.height as f32);
    let cells = |pixels: f32, cell: f32| (pixels / cell).ceil() as u32;
    let fraction = |percent: u32| percent.min(100) as f32 / 100.;
    let both_auto = file.width == Length::Auto && file.height == Length::Auto;
    // The size asked for, in character cells and in pixels. An `Auto` next to another length
    // waits for it.
    let width = match file.width {
        Length::Cells(columns) => Some((columns, columns as f32 * cell_width)),
        Length::Pixels(pixels) => Some((cells(pixels as f32, cell_width), pixels as f32)),
        Length::Percent(percent) => {
            let pixels = room.columns as f32 * cell_width * fraction(percent);
            Some((
                (room.columns as f32 * fraction(percent)).ceil() as u32,
                pixels,
            ))
        }
        Length::Auto if both_auto => Some((cells(image_width, cell_width), image_width)),
        Length::Auto => None,
    };
    let (mut rows, mut height) = match (file.height, width) {
        (Length::Cells(rows), _) => (rows, rows as f32 * cell_height),
        (Length::Pixels(pixels), _) => (cells(pixels as f32, cell_height), pixels as f32),
        (Length::Percent(percent), _) => {
            let pixels = room.lines as f32 * cell_height * fraction(percent);
            (
                (room.lines as f32 * fraction(percent)).ceil() as u32,
                pixels,
            )
        }
        (Length::Auto, Some((_, width))) if !both_auto => {
            let pixels = width * image_height / image_width;
            (cells(pixels, cell_height), pixels)
        }
        (Length::Auto, _) => (cells(image_height, cell_height), image_height),
    };
    let (mut columns, mut width) = width.unwrap_or_else(|| {
        let pixels = height * image_width / image_height;
        (cells(pixels, cell_width), pixels)
    });
    columns = columns.max(1);
    rows = rows.max(1);
    let room_width = room.columns.saturating_sub(room.column).max(1);
    if columns > room_width {
        // The height follows the width in pixels, as whole rows would leave the image
        // narrower than the room once it keeps its shape.
        let room_pixels = room_width as f32 * cell_width;
        height *= room_pixels / width;
        width = room_pixels;
        columns = room_width;
        rows = cells(height, cell_height).max(1);
    }
    let (drawn_width, drawn_height) = if file.preserve_aspect_ratio {
        let scale = (width / image_width).min(height / image_height);
        (image_width * scale, image_height * scale)
    } else {
        (width, height)
    };
    Placement {
        image: key,
        id: None,
        z: 0,
        columns,
        rows,
        source: Source {
            x: 0,
            y: 0,
            width: image.width,
            height: image.height,
        },
        drawn: Drawn {
            left: 0.,
            top: 0.,
            width: drawn_width / cell_width,
            height: drawn_height / cell_height,
        },
        screen,
    }
}

impl Graphics {
    /// Runs the OSC 1337 command `string`: a whole inline file of iTerm2, or a part of a
    /// multipart file. A `FilePart` or a `FileEnd` without a `MultipartFile` before it draws
    /// nothing, and so does a multipart file whose state command, with its arguments and its
    /// parts, would be longer than a string that the scanner keeps.
    pub(super) fn run_iterm<L: EventListener>(&mut self, term: &mut Term<L>, string: &[u8]) {
        match Command::parse(string) {
            Some(Command::File(file)) => self.run_inline_file(term, file),
            Some(Command::MultipartFile(arguments)) => {
                self.multipart = (state::multipart_length(arguments.len(), 0)
                    <= self.longest_string)
                    .then(|| Multipart {
                        arguments: arguments.to_vec(),
                        contents: Vec::new(),
                    });
            }
            Some(Command::FilePart(part)) => {
                if let Some(multipart) = self.multipart.as_mut() {
                    multipart.contents.extend_from_slice(part);
                    let length = state::multipart_length(
                        multipart.arguments.len(),
                        multipart.contents.len(),
                    );
                    if length > self.longest_string {
                        self.multipart = None;
                    }
                }
            }
            Some(Command::FileEnd) => {
                if let Some(multipart) = self.multipart.take() {
                    let file = InlineFile::of(&multipart.arguments, &multipart.contents);
                    self.run_inline_file(term, file);
                }
            }
            None => {}
        }
    }

    /// Shows an inline file of iTerm2 at the cursor. iTerm2 sends no reply, so a download
    /// (`inline=0`) and a file that holds no PNG, JPEG or GIF draw nothing and say nothing.
    fn run_inline_file<L: EventListener>(&mut self, term: &mut Term<L>, file: InlineFile) {
        if !file.inline {
            return;
        }
        let Some(image) = base64::decode(file.contents).and_then(image) else {
            return;
        };
        // The image shrinks to the columns from the cursor to the right edge, which a cursor
        // that waits there has only after it moves to the next line.
        cells::wrap_waiting_cursor(term);
        let grid = term.grid();
        let room = Room {
            columns: grid.columns() as u32,
            lines: grid.screen_lines() as u32,
            column: grid.cursor.point.column.0 as u32,
        };
        let cell = self.cell;
        self.show_at_cursor(
            term,
            image,
            |image, key, screen| Some(placement(&file, image, key, cell, room, screen)),
            Cursor::MovesAsText,
        );
    }
}
