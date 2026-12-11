//! The images of one terminal and their placements, within the limit of decoded images that
//! `docs/design.md` (Terminal features) gives each terminal. This module is in the pure core,
//! and the store changes in place, because it belongs to the parsed terminal that every byte
//! of a shell's output passes through (`docs/rust-standards.md`, Ownership and speed).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The most bytes of decoded images that one terminal holds.
pub(crate) const LIMIT: usize = 64 * 1024 * 1024;

/// The bytes of one decoded pixel.
const PIXEL: usize = 4;

/// The store's own number for an image, which grows with each new image, so a smaller one is
/// older.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ImageKey(pub(crate) u32);

/// The store's own number for a placement, which the character cells of the placement carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlacementKey(pub(crate) u32);

/// How an image's bytes hold its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// A PNG file.
    Png,
    /// Red, green and blue, one byte each, row after row.
    Rgb,
    /// Red, green, blue and alpha, one byte each, row after row.
    Rgba,
    /// A JPEG file.
    Jpeg,
    /// A GIF file with one frame.
    Gif,
}

impl Format {
    /// The number that names the format in the state of a shell host's terminal: Kitty's `f`
    /// for its formats, and numbers of Ruta's own for the others.
    pub(crate) fn code(self) -> u32 {
        match self {
            Format::Png => 100,
            Format::Rgb => 24,
            Format::Rgba => 32,
            Format::Jpeg => 101,
            Format::Gif => 102,
        }
    }

    /// The format that `code` names, or `None` for a number that names none.
    pub(crate) fn of_code(code: u32) -> Option<Format> {
        [
            Format::Png,
            Format::Rgb,
            Format::Rgba,
            Format::Jpeg,
            Format::Gif,
        ]
        .into_iter()
        .find(|format| format.code() == code)
    }
}

/// An image as a program sent it, before the window decodes it into pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) format: Format,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bytes: Arc<[u8]>,
}

/// A format of image files that the window decodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileFormat {
    Png,
    Jpeg,
    Gif,
    /// Netpbm's PAM, which wraps raw pixels with their size.
    Pam,
}

impl Image {
    /// The image as a file that the window decodes: a file as it is, and raw pixels in a PAM
    /// header.
    pub(crate) fn to_file(&self) -> (FileFormat, Vec<u8>) {
        let (depth, kind) = match self.format {
            Format::Png => return (FileFormat::Png, self.bytes.to_vec()),
            Format::Jpeg => return (FileFormat::Jpeg, self.bytes.to_vec()),
            Format::Gif => return (FileFormat::Gif, self.bytes.to_vec()),
            Format::Rgb => (3, "RGB"),
            Format::Rgba => (4, "RGB_ALPHA"),
        };
        let header = format!(
            "P7\nWIDTH {}\nHEIGHT {}\nDEPTH {depth}\nMAXVAL 255\nTUPLTYPE {kind}\nENDHDR\n",
            self.width, self.height
        );
        let mut file = Vec::with_capacity(header.len() + self.bytes.len());
        file.extend_from_slice(header.as_bytes());
        file.extend_from_slice(&self.bytes);
        (FileFormat::Pam, file)
    }

    /// The bytes that the image takes once decoded, which the store's limit counts.
    pub(crate) fn decoded_size(&self) -> usize {
        self.width as usize * self.height as usize * PIXEL
    }
}

/// An image in the store, with the names that the program gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) image: Image,
    /// The image id of Kitty's protocol (`i`).
    pub(crate) id: Option<u32>,
    /// The image number of Kitty's protocol (`I`).
    pub(crate) number: Option<u32>,
    /// Whether the image was placed since a command last deleted its last placement. Such an
    /// image goes once its last placement has left the terminal, as `docs/design.md` drops an
    /// image with its lines.
    pub(crate) placed: bool,
}

/// The screen a placement was made on. The alternate screen keeps its own placements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Normal,
    Alternate,
}

/// A rectangle of an image's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Where the source rectangle is drawn, in character cells from the top left corner of the
/// placement's first cell, so it follows a change of the font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// An image shown in a rectangle of character cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) image: ImageKey,
    /// The placement id of Kitty's protocol (`p`).
    pub(crate) id: Option<u32>,
    /// Below zero the image is drawn under the text, and from zero on over it.
    pub(crate) z: i32,
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) source: Source,
    pub(crate) drawn: Drawn,
    pub(crate) screen: Screen,
}

/// Why the store takes no new image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TooBig;

/// The images and placements of one terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Store {
    images: BTreeMap<ImageKey, Stored>,
    placements: BTreeMap<PlacementKey, Placement>,
    next_image: u32,
    next_placement: u32,
    /// The bytes of decoded images that the images take.
    size: usize,
}

impl Store {
    /// Keeps `stored`, and drops the oldest images until the new one fits in `LIMIT`. An
    /// image with the same id goes first, with its placements.
    ///
    /// # Errors
    ///
    /// Returns `TooBig` for an image that alone takes more than `LIMIT`.
    pub(crate) fn insert(&mut self, stored: Stored) -> Result<ImageKey, TooBig> {
        let size = stored.image.decoded_size();
        if size > LIMIT {
            return Err(TooBig);
        }
        if let Some(id) = stored.id
            && let Some(old) = self.key_of_id(id)
        {
            self.remove_image(old);
        }
        self.make_room(size);
        let key = free_key(&self.images, self.next_image, ImageKey);
        self.next_image = key.0.wrapping_add(1);
        self.size += size;
        self.images.insert(key, stored);
        Ok(key)
    }

    /// Drops the oldest images until one of `size` bytes decoded fits in `LIMIT`.
    fn make_room(&mut self, size: usize) {
        while self.size + size > LIMIT {
            let Some(&oldest) = self.images.keys().next() else {
                break;
            };
            self.remove_image(oldest);
        }
    }

    /// Keeps an image under `key`, as the state of a shell host's terminal gives it, in place
    /// of an image with the same key. A program can print the state's commands too, so the
    /// image keeps the limit as a new one does, and one over the limit alone is dropped.
    pub(crate) fn restore_image(&mut self, key: ImageKey, stored: Stored) {
        self.remove_image(key);
        let size = stored.image.decoded_size();
        if size > LIMIT {
            return;
        }
        self.make_room(size);
        self.size += size;
        self.next_image = self.next_image.max(key.0.saturating_add(1));
        self.images.insert(key, stored);
    }

    /// Keeps a placement under `key`, as the state of a shell host's terminal gives it.
    pub(crate) fn restore_placement(&mut self, key: PlacementKey, placement: Placement) {
        self.next_placement = self.next_placement.max(key.0.saturating_add(1));
        self.placements.insert(key, placement);
    }

    /// Makes the next keys at least these, so that a placement made later never takes the key
    /// of one that the character cells still name.
    pub(crate) fn restore_next(&mut self, image: u32, placement: u32) {
        self.next_image = self.next_image.max(image);
        self.next_placement = self.next_placement.max(placement);
    }

    /// The next keys, which the state of the terminal carries.
    pub(crate) fn next_keys(&self) -> (u32, u32) {
        (self.next_image, self.next_placement)
    }

    /// Keeps `placement`, and returns the key its character cells carry.
    pub(crate) fn place(&mut self, placement: Placement) -> PlacementKey {
        let key = free_key(&self.placements, self.next_placement, PlacementKey);
        self.next_placement = key.0.wrapping_add(1);
        if let Some(stored) = self.images.get_mut(&placement.image) {
            stored.placed = true;
        }
        self.placements.insert(key, placement);
        key
    }

    pub(crate) fn image(&self, key: ImageKey) -> Option<&Stored> {
        self.images.get(&key)
    }

    pub(crate) fn placement(&self, key: PlacementKey) -> Option<&Placement> {
        self.placements.get(&key)
    }

    pub(crate) fn images(&self) -> impl Iterator<Item = (ImageKey, &Stored)> {
        self.images.iter().map(|(&key, stored)| (key, stored))
    }

    pub(crate) fn placements(&self) -> impl Iterator<Item = (PlacementKey, &Placement)> {
        self.placements
            .iter()
            .map(|(&key, placement)| (key, placement))
    }

    /// The image with the id `id`.
    pub(crate) fn key_of_id(&self, id: u32) -> Option<ImageKey> {
        self.images
            .iter()
            .find(|(_, stored)| stored.id == Some(id))
            .map(|(&key, _)| key)
    }

    /// The newest image with the number `number`.
    pub(crate) fn key_of_number(&self, number: u32) -> Option<ImageKey> {
        self.images
            .iter()
            .rev()
            .find(|(_, stored)| stored.number == Some(number))
            .map(|(&key, _)| key)
    }

    /// An id that no image has, for an image that a program named only by its number.
    pub(crate) fn free_id(&self) -> u32 {
        let used: BTreeSet<u32> = self
            .images
            .values()
            .filter_map(|stored| stored.id)
            .collect();
        (1..=u32::MAX)
            .find(|id| !used.contains(id))
            .unwrap_or(u32::MAX)
    }

    /// Drops the placements of Kitty's protocol that `deleted` picks. With `free`, an image
    /// left without a placement goes too, as an uppercase delete of Kitty's protocol asks.
    /// Without it, the image stays for a later put. An image of sixel or iTerm2 has no id, so
    /// a program can't place it again, and its placements go only with their character cells.
    pub(crate) fn delete_placements(
        &mut self,
        deleted: impl Fn(PlacementKey, &Placement) -> bool,
        free: bool,
    ) {
        let gone: Vec<(PlacementKey, ImageKey)> = self
            .placements
            .iter()
            .filter(|(_, placement)| {
                self.images
                    .get(&placement.image)
                    .is_some_and(|stored| stored.id.is_some())
            })
            .filter(|(key, placement)| deleted(**key, placement))
            .map(|(&key, placement)| (key, placement.image))
            .collect();
        for (key, _) in &gone {
            self.placements.remove(key);
        }
        let images: BTreeSet<ImageKey> = gone.into_iter().map(|(_, image)| image).collect();
        // An image that keeps a placement is still placed, and goes with its last one.
        for image in images {
            if self.has_placement(image) {
                continue;
            }
            if free {
                self.remove_image(image);
            } else if let Some(stored) = self.images.get_mut(&image) {
                stored.placed = false;
            }
        }
    }

    /// Drops the images that `deleted` picks, with their placements.
    pub(crate) fn delete_images(&mut self, deleted: impl Fn(&Stored) -> bool) {
        let gone: Vec<ImageKey> = self
            .images
            .iter()
            .filter(|(_, stored)| deleted(stored))
            .map(|(&key, _)| key)
            .collect();
        for key in gone {
            self.remove_image(key);
        }
    }

    /// Drops the placements of `screen` that no character cell carries any longer, because
    /// their lines left the scrollback or a program wrote over them, and the images that lost
    /// their last placement that way. `screen` is the screen that shows, and `shown` the
    /// placements that its cells carry. The placements of the alternate screen go when the
    /// normal screen shows, because a program that shows the alternate screen again starts
    /// with it empty.
    pub(crate) fn drop_unshown(&mut self, screen: Screen, shown: &BTreeSet<PlacementKey>) {
        let gone: Vec<PlacementKey> = self
            .placements
            .iter()
            .filter(|(key, placement)| match (placement.screen, screen) {
                (Screen::Alternate, Screen::Normal) => true,
                (Screen::Normal, Screen::Alternate) => false,
                (Screen::Normal, Screen::Normal) | (Screen::Alternate, Screen::Alternate) => {
                    !shown.contains(key)
                }
            })
            .map(|(&key, _)| key)
            .collect();
        for key in gone {
            self.placements.remove(&key);
        }
        let orphans: Vec<ImageKey> = self
            .images
            .iter()
            .filter(|(key, stored)| stored.placed && !self.has_placement(**key))
            .map(|(&key, _)| key)
            .collect();
        for key in orphans {
            self.remove_image(key);
        }
    }

    fn has_placement(&self, image: ImageKey) -> bool {
        self.placements
            .values()
            .any(|placement| placement.image == image)
    }

    /// Drops the image `key` with its placements.
    pub(crate) fn delete_image(&mut self, key: ImageKey) {
        self.remove_image(key);
    }

    fn remove_image(&mut self, key: ImageKey) {
        if let Some(stored) = self.images.remove(&key) {
            self.size -= stored.image.decoded_size();
        }
        self.placements
            .retain(|_, placement| placement.image != key);
    }
}

/// The first key from the number `next` on that `map` doesn't hold, made by `key`. The numbers
/// go round past `u32::MAX`, which only a program that printed the state's commands with the
/// last numbers reaches.
fn free_key<K: Ord, T>(map: &BTreeMap<K, T>, next: u32, key: impl Fn(u32) -> K) -> K {
    (next..=u32::MAX)
        .chain(0..next)
        .map(&key)
        .find(|candidate| !map.contains_key(candidate))
        .unwrap_or_else(|| key(next))
}
