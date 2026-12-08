//! The images that programs draw in a terminal through Kitty's graphics protocol and iTerm2's
//! inline files: the commands that the output carries, the store of images and placements, the
//! character cells that show them, and the state that rebuilds them in a window that connects
//! (`docs/design.md`, Terminal features). The window and the shell host each keep one per
//! terminal, as each keeps a terminal state. This module is in the pure core, except the file
//! reading of `file.rs`.

use std::borrow::Cow;
use std::fmt::Write as _;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Handler, Processor, StdSyncHandler};

use self::cells::{Cursor, Mark};
use self::iterm::{Command, InlineFile, Room};
use self::kitty::{CellSize, Controls, Data, Error};
use self::scanner::{Kind, Piece, Scanner};
use self::store::{Drawn, Format, Screen, Source, Store, Stored};
use crate::character_cells::CharacterCellSize;
use crate::pty::Size;

mod base64;
mod cells;
pub(crate) mod file;
mod headers;
mod iterm;
mod kitty;
mod scanner;
mod sixel;
mod store;

pub(crate) use self::cells::is_mark;
pub(crate) use self::kitty::FileRequest;
pub(crate) use self::sixel::with_sixel_attribute;
pub(crate) use self::store::{FileFormat, Image, ImageKey, Placement, PlacementKey};

/// `bytes` in base64, as the commands of Kitty's protocol carry data.
#[cfg(test)]
pub(crate) fn base64_of(bytes: &[u8]) -> String {
    base64::encode(bytes)
}

/// Reads the file of a transmission by file, or gives `None` when it can't.
pub(crate) type ReadFile = fn(&FileRequest) -> Option<Vec<u8>>;

/// The `ReadFile` of a terminal that reads no file: the window's, because the shell host
/// reads them and sends the window their data (`Forwarding`).
pub(crate) fn no_files(_: &FileRequest) -> Option<Vec<u8>> {
    None
}

/// Whether the caller sends the output on, as the shell host sends it to its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Forwarding {
    On,
    Off,
}

/// What a terminal makes of a read of output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Advanced<'a> {
    /// The replies to the program, in order.
    pub(crate) replies: Vec<String>,
    /// With `Forwarding::On`, the output to send on: the read, with each transmission by file
    /// turned into one of the file's data, and with a command that a later read ends held
    /// back until then.
    pub(crate) forward: Option<Cow<'a, [u8]>>,
}

/// What a character cell shows of an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown<'a> {
    pub(crate) placement_key: PlacementKey,
    pub(crate) key: ImageKey,
    pub(crate) image: &'a Image,
    pub(crate) placement: &'a Placement,
    /// The cell's column and row in the placement.
    pub(crate) column: u32,
    pub(crate) row: u32,
}

/// The images of one terminal, and the commands that its output holds unfinished.
pub(crate) struct Images {
    scanner: Scanner,
    graphics: Graphics,
}

/// A transmission whose data comes in chunks (`m=1`).
struct Transfer {
    controls: Controls,
    data: Vec<u8>,
}

/// A multipart file of iTerm2 whose `FileEnd` hasn't come yet.
struct Multipart {
    /// The arguments of its `MultipartFile`.
    arguments: Vec<u8>,
    /// Its parts so far, in base64. A part may end inside a group of four characters, so they
    /// decode together at the end.
    contents: Vec<u8>,
}

/// What a command made: the reply to the program, and the command to send on in its place.
#[derive(Default)]
struct Ran {
    reply: Option<String>,
    forward: Option<Vec<u8>>,
}

/// The store and what running a command needs besides the terminal.
struct Graphics {
    store: Store,
    transfer: Option<Transfer>,
    multipart: Option<Multipart>,
    cell: CellSize,
    read_file: ReadFile,
    /// Changes with each change of the store, so a window decodes images only after one.
    version: u64,
}

impl Images {
    /// No images, for a terminal of `size` whose transmissions by file `read_file` reads.
    pub(crate) fn new(size: Size, read_file: ReadFile) -> Images {
        Images {
            scanner: Scanner::default(),
            graphics: Graphics {
                store: Store::default(),
                transfer: None,
                multipart: None,
                cell: cell_size(size),
                read_file,
                version: 0,
            },
        }
    }

    /// Takes the terminal's new size, whose character cells size later placements.
    pub(crate) fn resize(&mut self, size: Size) {
        self.graphics.cell = cell_size(size);
    }

    /// Parses `output` into `term` with `parser`, and runs each image command at its place in
    /// the output.
    // Every byte that a shell writes passes through here, so the images and the terminal
    // change in place, and a read without a command goes to the parser in one piece.
    pub(crate) fn advance<'a, L: EventListener>(
        &mut self,
        parser: &mut Processor<StdSyncHandler>,
        term: &mut Term<L>,
        output: &'a [u8],
        forwarding: Forwarding,
    ) -> Advanced<'a> {
        if self.scanner.passes(output) {
            parser.advance(term, output);
            return Advanced {
                replies: Vec::new(),
                forward: (forwarding == Forwarding::On).then_some(Cow::Borrowed(output)),
            };
        }
        let mut replies = Vec::new();
        let mut forward = (forwarding == Forwarding::On).then(|| Vec::with_capacity(output.len()));
        let graphics = &mut self.graphics;
        self.scanner.scan(output, |piece| match piece {
            Piece::Bytes(bytes) => {
                parser.advance(term, bytes);
                if let Some(forward) = forward.as_mut() {
                    forward.extend_from_slice(bytes);
                }
            }
            Piece::String(kind, string) => {
                // vte holds back the bytes of a synchronized update until it ends, and the
                // command runs at once, so the update ends first. The command then acts on
                // the cursor where the output before it left it (`docs/facts.md`).
                if parser.sync_timeout().sync_timeout().is_some() {
                    parser.stop_sync(term);
                }
                let ran = graphics.run(term, kind, &string, forwarding);
                replies.extend(ran.reply);
                if let Some(forward) = forward.as_mut() {
                    forward.extend_from_slice(kind.introducer());
                    forward.extend_from_slice(ran.forward.as_deref().unwrap_or(&string));
                    forward.extend_from_slice(b"\x1b\\");
                }
            }
        });
        Advanced {
            replies,
            forward: forward.map(Cow::Owned),
        }
    }

    /// What `cell` shows of an image, or `None` when it shows none.
    pub(crate) fn shown(&self, cell: &Cell) -> Option<Shown<'_>> {
        cell.extra.as_ref()?;
        let mark = Mark::of_cell(cell)?;
        let store = &self.graphics.store;
        let placement = store.placement(mark.placement)?;
        let stored = store.image(placement.image)?;
        Some(Shown {
            placement_key: mark.placement,
            key: placement.image,
            image: &stored.image,
            placement,
            column: mark.column,
            row: mark.row,
        })
    }

    /// The image of `key`, if the store still has it.
    pub(crate) fn image(&self, key: ImageKey) -> Option<&Image> {
        self.graphics.store.image(key).map(|stored| &stored.image)
    }

    /// The keys of the images that the terminal holds.
    pub(crate) fn keys(&self) -> impl Iterator<Item = ImageKey> {
        self.graphics.store.images().map(|(key, _)| key)
    }

    /// A number that changes with each change of the images.
    pub(crate) fn version(&self) -> u64 {
        self.graphics.version
    }

    /// How many images the terminal holds.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.graphics.store.images().count()
    }

    /// Drops the placements that left the terminal with their lines, and the images that went
    /// with them.
    pub(crate) fn drop_unshown<L: EventListener>(&mut self, term: &Term<L>) {
        self.graphics.drop_unshown(term);
    }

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

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Area {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    /// The part of `self` inside `other`, or `None` when they don't meet.
    fn intersect(&self, other: &Area) -> Option<Area> {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        (right > left && bottom > top).then_some(Area {
            left,
            top,
            width: right - left,
            height: bottom - top,
        })
    }
}

/// How a run of character cells in one row draws the part of an image that they show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawing {
    /// The part of the window that shows the image.
    pub(crate) shown: Area,
    /// Where the whole image lies, so that its source rectangle covers the placement's drawn
    /// rectangle.
    pub(crate) image: Area,
}

/// How `cells` character cells in a row, the first at `origin` and at `column` and `row` of
/// `placement`, draw the image of size `width` by `height`, on cells of `cell`. `None` when
/// they show none of it, as the cells of a letterboxed image's margin.
pub(crate) fn drawing(
    placement: &Placement,
    (width, height): (u32, u32),
    (column, row): (u32, u32),
    origin: (f32, f32),
    cells: u32,
    cell: CharacterCellSize,
) -> Option<Drawing> {
    let corner = (
        origin.0 - column as f32 * cell.width,
        origin.1 - row as f32 * cell.height,
    );
    let drawn = Area {
        left: corner.0 + placement.drawn.left * cell.width,
        top: corner.1 + placement.drawn.top * cell.height,
        width: placement.drawn.width * cell.width,
        height: placement.drawn.height * cell.height,
    };
    let source = placement.source;
    let scale = (
        drawn.width / source.width as f32,
        drawn.height / source.height as f32,
    );
    let run = Area {
        left: origin.0,
        top: origin.1,
        width: cells as f32 * cell.width,
        height: cell.height,
    };
    Some(Drawing {
        shown: run.intersect(&drawn)?,
        image: Area {
            left: drawn.left - source.x as f32 * scale.0,
            top: drawn.top - source.y as f32 * scale.1,
            width: width as f32 * scale.0,
            height: height as f32 * scale.1,
        },
    })
}

fn cell_size(size: Size) -> CellSize {
    CellSize {
        width: size.cell_width,
        height: size.cell_height,
    }
}

/// The screen that `term` shows.
fn screen_of<L>(term: &Term<L>) -> Screen {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        Screen::Alternate
    } else {
        Screen::Normal
    }
}

impl Graphics {
    /// Runs the command `string` of `kind`. The commands of Ruta's own come in the state of a
    /// shell host's terminal, whose later parts arrive as output. A program that prints one
    /// changes only the images of its own terminal, as a command of Kitty's protocol does.
    fn run<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        kind: Kind,
        string: &[u8],
        forwarding: Forwarding,
    ) -> Ran {
        match (kind, string) {
            (Kind::Apc, [b'G', command @ ..]) => self.run_kitty(term, command, forwarding),
            (Kind::Apc, _) => {
                self.restore(string);
                Ran::default()
            }
            (Kind::Dcs, _) => {
                self.run_sixel(term, string);
                Ran::default()
            }
            (Kind::Osc, _) => {
                self.run_iterm(term, string);
                Ran::default()
            }
        }
    }

    /// Places the sixel image of the DCS string `string` at the cursor, and moves the cursor
    /// below it, as sixel scrolling mode does. vte runs no DCS string (`docs/facts.md`), so a
    /// string that isn't sixel changes nothing.
    fn run_sixel<L: EventListener>(&mut self, term: &mut Term<L>, string: &[u8]) {
        let Some(image) = sixel::decode(string, store::LIMIT) else {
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

    /// Runs a command of Kitty's graphics protocol, `command` after its `G`.
    fn run_kitty<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        command: &[u8],
        forwarding: Forwarding,
    ) -> Ran {
        let (text, data) = match command.iter().position(|&byte| byte == b';') {
            Some(at) => (&command[..at], &command[at + 1..]),
            None => (command, &[][..]),
        };
        if let Some(mut transfer) = self.transfer.take() {
            let chunk = Controls::parse(text);
            let Some(bytes) = base64::decode(data) else {
                return Ran {
                    reply: kitty::reply(&transfer.controls, None, Err(kitty::BAD_BASE64)),
                    forward: None,
                };
            };
            transfer.data.extend_from_slice(&bytes);
            if chunk.more {
                self.transfer = Some(transfer);
                return Ran::default();
            }
            return Ran {
                reply: self.complete(term, &transfer.controls, Ok(transfer.data)),
                forward: None,
            };
        }
        let controls = Controls::parse(text);
        let data = kitty::data(&controls, data);
        match data {
            Ok(Data::Direct(bytes)) if controls.more => {
                self.transfer = Some(Transfer {
                    controls,
                    data: bytes,
                });
                Ran::default()
            }
            Ok(Data::Direct(bytes)) => Ran {
                reply: self.complete(term, &controls, Ok(bytes)),
                forward: None,
            },
            Ok(Data::File(request)) => match (self.read_file)(&request) {
                Some(bytes) => Ran {
                    forward: (forwarding == Forwarding::On).then(|| kitty::as_direct(text, &bytes)),
                    reply: self.complete(term, &controls, Ok(bytes)),
                },
                None => Ran {
                    reply: self.complete(term, &controls, Err(kitty::BAD_FILE)),
                    forward: None,
                },
            },
            Err(error) => Ran {
                reply: self.complete(term, &controls, Err(error)),
                forward: None,
            },
        }
    }

    /// Runs the OSC 1337 command `string`: a whole inline file of iTerm2, or a part of a
    /// multipart file. A `FilePart` or a `FileEnd` without a `MultipartFile` before it, and
    /// parts longer than a string can be, draw nothing.
    fn run_iterm<L: EventListener>(&mut self, term: &mut Term<L>, string: &[u8]) {
        match Command::parse(string) {
            Some(Command::File(file)) => self.run_inline_file(term, file),
            Some(Command::MultipartFile(arguments)) => {
                self.multipart = Some(Multipart {
                    arguments: arguments.to_vec(),
                    contents: Vec::new(),
                });
            }
            Some(Command::FilePart(part)) => {
                if let Some(multipart) = self.multipart.as_mut() {
                    multipart.contents.extend_from_slice(part);
                    if multipart.contents.len() > scanner::LONGEST_STRING {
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
        let Some(image) = base64::decode(file.contents).and_then(iterm::image) else {
            return;
        };
        // A cursor that waits at the right edge for the next character moves to the next line
        // first, as that character would.
        if term.grid().cursor.input_needs_wrap {
            term.linefeed();
            term.carriage_return();
        }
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
            |image, key, screen| Some(iterm::placement(&file, image, key, cell, room, screen)),
            Cursor::MovesAsText,
        );
    }

    /// Keeps `image`, which has no id to place it again by, places it at the cursor where
    /// `placement` puts it, and moves the cursor as `cursor` says. An image over the limit, or
    /// without a placement, draws nothing.
    fn show_at_cursor<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        image: Image,
        placement: impl FnOnce(&Image, ImageKey, Screen) -> Option<Placement>,
        cursor: Cursor,
    ) {
        self.drop_unshown(term);
        let stored = Stored {
            image,
            id: None,
            number: None,
            placed: true,
        };
        let Ok(key) = self.store.insert(stored) else {
            return;
        };
        self.version += 1;
        let Some(placement) = self
            .store
            .image(key)
            .and_then(|stored| placement(&stored.image, key, screen_of(term)))
        else {
            return;
        };
        let (columns, rows) = (placement.columns, placement.rows);
        let placement_key = self.store.place(placement);
        cells::mark(term, placement_key, columns, rows, cursor);
    }

    /// Runs the action of `controls` with the whole of its data, and gives the reply.
    fn complete<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        controls: &Controls,
        data: Result<Vec<u8>, Error>,
    ) -> Option<String> {
        if let Err(error) = kitty::check_names(controls) {
            return kitty::reply(controls, None, Err(error));
        }
        match controls.action {
            b't' | b'T' => {
                let stored = data.and_then(|bytes| kitty::image(controls, bytes));
                let (id, outcome) = match stored {
                    Ok(image) => match self.keep(term, controls, image) {
                        Ok((key, id)) => {
                            let outcome = if controls.action == b'T' {
                                self.put(term, controls, key)
                            } else {
                                Ok(())
                            };
                            (Some(id), outcome)
                        }
                        Err(error) => (None, Err(error)),
                    },
                    Err(error) => (None, Err(error)),
                };
                kitty::reply(controls, id, outcome)
            }
            b'q' => {
                let outcome = data
                    .and_then(|bytes| kitty::image(controls, bytes))
                    .map(|_| ());
                kitty::reply(controls, None, outcome)
            }
            b'p' => {
                let key = match controls.id {
                    0 => self.newest_with_number(controls.number),
                    id => self.store.key_of_id(id),
                };
                let outcome = key
                    .ok_or(kitty::NO_IMAGE)
                    .and_then(|key| self.put(term, controls, key));
                kitty::reply(controls, None, outcome)
            }
            b'd' => {
                self.delete(term, controls);
                None
            }
            b'f' | b'a' | b'c' => kitty::reply(controls, None, Err(kitty::NO_ANIMATION)),
            _ => kitty::reply(controls, None, Err(kitty::UNKNOWN_ACTION)),
        }
    }

    fn newest_with_number(&self, number: u32) -> Option<ImageKey> {
        (number != 0)
            .then(|| self.store.key_of_number(number))
            .flatten()
    }

    /// Keeps `image` under the names of `controls`, after dropping the placements that left
    /// the terminal, so the limit counts only images that can still show. Returns its key and
    /// its id.
    fn keep<L: EventListener>(
        &mut self,
        term: &Term<L>,
        controls: &Controls,
        image: Image,
    ) -> Result<(ImageKey, u32), Error> {
        self.drop_unshown(term);
        let id = match controls.id {
            0 => self.store.free_id(),
            id => id,
        };
        let stored = Stored {
            image,
            // An image named only by its number gets an id of its own, which the reply gives.
            id: Some(id),
            number: (controls.number != 0).then_some(controls.number),
            placed: false,
        };
        let key = self.store.insert(stored).map_err(|_| kitty::TOO_BIG)?;
        self.version += 1;
        Ok((key, id))
    }

    /// Places the image `key` at the cursor as `controls` say.
    fn put<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        controls: &Controls,
        key: ImageKey,
    ) -> Result<(), Error> {
        if controls.unicode == 1 {
            return Err(kitty::NO_PLACEHOLDERS);
        }
        if controls.parent != 0 {
            return Err(kitty::NO_RELATIVE);
        }
        let stored = self.store.image(key).ok_or(kitty::NO_IMAGE)?;
        let placement = kitty::placement(controls, &stored.image, key, self.cell, screen_of(term))?;
        // A put with the id of a placement of the image moves that placement.
        if let Some(id) = placement.id {
            self.store
                .delete_placements(|_, old| old.image == key && old.id == Some(id), false);
        }
        let (columns, rows) = (placement.columns, placement.rows);
        let placement_key = self.store.place(placement);
        cells::mark(term, placement_key, columns, rows, controls.cursor);
        self.version += 1;
        Ok(())
    }

    /// Deletes what `controls.delete` names. A lowercase letter keeps the images for a later
    /// put, and an uppercase one drops those left without a placement.
    fn delete<L: EventListener>(&mut self, term: &Term<L>, controls: &Controls) {
        let free = controls.delete.is_ascii_uppercase();
        let grid = term.grid();
        let screen_lines = 0..grid.screen_lines() as i32;
        let all_columns = 0..grid.columns();
        let cursor = grid.cursor.point;
        // The protocol counts columns and rows from 1.
        let column = (controls.x.max(1) - 1) as usize;
        let line = (controls.y.max(1) - 1) as i32;
        let at = |lines: std::ops::Range<i32>, columns: std::ops::Range<usize>| {
            cells::placements_at(grid, lines, columns)
        };
        match controls.delete.to_ascii_lowercase() {
            b'a' => {
                let shown = at(screen_lines, all_columns);
                self.store
                    .delete_placements(|key, _| shown.contains(&key), free);
            }
            b'i' | b'n' => {
                let image = if controls.delete.eq_ignore_ascii_case(&b'i') {
                    self.store.key_of_id(controls.id)
                } else {
                    self.newest_with_number(controls.number)
                };
                let Some(image) = image else {
                    return;
                };
                let placement = (controls.placement != 0).then_some(controls.placement);
                self.store.delete_placements(
                    |_, old| old.image == image && placement.is_none_or(|id| old.id == Some(id)),
                    free,
                );
                if free && placement.is_none() {
                    self.store.delete_image(image);
                }
            }
            b'c' => {
                let shown = at(
                    cursor.line.0..cursor.line.0 + 1,
                    cursor.column.0..cursor.column.0 + 1,
                );
                self.store
                    .delete_placements(|key, _| shown.contains(&key), free);
            }
            b'p' | b'q' => {
                let shown = at(line..line + 1, column..column + 1);
                let z = (controls.delete.eq_ignore_ascii_case(&b'q')).then_some(controls.z);
                self.store.delete_placements(
                    |key, old| shown.contains(&key) && z.is_none_or(|z| old.z == z),
                    free,
                );
            }
            b'x' => {
                let shown = at(screen_lines, column..column + 1);
                self.store
                    .delete_placements(|key, _| shown.contains(&key), free);
            }
            b'y' => {
                let shown = at(line..line + 1, all_columns);
                self.store
                    .delete_placements(|key, _| shown.contains(&key), free);
            }
            b'z' => self
                .store
                .delete_placements(|_, old| old.z == controls.z, free),
            b'r' => {
                let ids = controls.x..=controls.y;
                let images: Vec<ImageKey> = self
                    .store
                    .images()
                    .filter(|(_, stored)| stored.id.is_some_and(|id| ids.contains(&id)))
                    .map(|(key, _)| key)
                    .collect();
                self.store
                    .delete_placements(|_, old| images.contains(&old.image), free);
                if free {
                    self.store
                        .delete_images(|stored| stored.id.is_some_and(|id| ids.contains(&id)));
                }
            }
            // Animation frames, and letters the protocol doesn't have.
            _ => return,
        }
        self.version += 1;
    }

    fn drop_unshown<L: EventListener>(&mut self, term: &Term<L>) {
        let shown = cells::placements_in(term.grid());
        let before = (self.store.images().count(), self.store.placements().count());
        self.store.drop_unshown(screen_of(term), &shown);
        if before != (self.store.images().count(), self.store.placements().count()) {
            self.version += 1;
        }
    }

    /// Takes one of the commands of `Images::state`.
    fn restore(&mut self, string: &[u8]) {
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

#[cfg(test)]
mod tests;
