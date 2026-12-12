//! The images that programs draw in a terminal through Kitty's graphics protocol and iTerm2's
//! inline files: the commands that the output carries, the store of images and placements, the
//! character cells that show them, and the state that rebuilds them in a window that connects
//! (`docs/design.md`, Terminal features). The window and the shell host each keep one per
//! terminal, as each keeps a terminal state. This module is in the pure core, except the file
//! reading of `file.rs`.

use std::borrow::Cow;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use self::cells::{Cursor, Mark};
use self::kitty::CellSize;
use self::scanner::{Kind, Piece, Scanner};
use self::store::{Screen, Store, Stored};
use crate::character_cells::CharacterCellSize;
use crate::terminal_size::Size;

mod base64;
mod cells;
pub(crate) mod file;
mod headers;
mod iterm;
mod kitty;
mod scanner;
mod sixel;
mod state;
mod store;

pub(crate) use self::cells::{foreground_without_mark, is_mark};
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

/// A transmission whose data comes in chunks (`m=1`). It holds at most as much data as the
/// state of a shell host's terminal carries, with its control data, in one string that the
/// scanner keeps. Without a bound the window and the shell host would each hold every chunk of
/// a program that sends chunks without end.
struct Transfer {
    /// The control data of its first chunk, which the later chunks act on.
    controls: kitty::Controls,
    /// The text of `controls` as it came, which the state of a shell host's terminal carries.
    control_text: Vec<u8>,
    data: TransferData,
}

/// The data of a transmission in chunks.
#[derive(Clone, Debug, PartialEq)]
enum TransferData {
    /// The data so far.
    Held(Vec<u8>),
    /// The data passed the longest transfer and is gone. A dropped transfer still reads its
    /// chunks, so they start no new command, and its last chunk gets `EFBIG`.
    Dropped,
}

impl Transfer {
    /// Whether the state command of a transfer whose control text is `control_text` fits in a
    /// string of `longest` bytes once the transfer drops its data.
    fn has_room(control_text: &[u8], longest: usize) -> bool {
        state::dropped_transfer_length(control_text.len()) <= longest
    }

    /// The transfer with `bytes` after its data, or dropped once the state command that
    /// carries it would pass `longest` bytes.
    #[must_use]
    fn with_chunk(self, bytes: &[u8], longest: usize) -> Transfer {
        let control = self.control_text.len();
        let data = match self.data {
            TransferData::Held(mut data)
                if state::transfer_length(control, data.len() + bytes.len()) <= longest =>
            {
                data.extend_from_slice(bytes);
                TransferData::Held(data)
            }
            TransferData::Held(_) | TransferData::Dropped => TransferData::Dropped,
        };
        Transfer { data, ..self }
    }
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
    /// The longest string that the scanner keeps, `scanner::LONGEST_STRING`, which a test sets
    /// lower to pass it with little data.
    longest_string: usize,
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
                longest_string: scanner::LONGEST_STRING,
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
        let longest = graphics.longest_string;
        self.scanner.scan(output, longest, |piece| match piece {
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

    fn drop_unshown<L: EventListener>(&mut self, term: &Term<L>) {
        let shown = cells::placements_in(term.grid());
        let before = (self.store.images().count(), self.store.placements().count());
        self.store.drop_unshown(screen_of(term), &shown);
        if before != (self.store.images().count(), self.store.placements().count()) {
            self.version += 1;
        }
    }
}

#[cfg(test)]
mod tests;
