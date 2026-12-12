//! The actions of Kitty's graphics protocol on a terminal's images: transmit, put, delete and
//! query, with their replies (`docs/design.md`, Terminal features). This module is in the pure
//! core.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;

use super::{Controls, Data, Error};
use crate::images::store::{Image, ImageKey, Stored};
use crate::images::{
    Forwarding, Graphics, Ran, Transfer, TransferData, base64, cells, kitty, screen_of,
};

impl Graphics {
    /// Runs a command of Kitty's graphics protocol, `command` after its `G`.
    pub(in crate::images) fn run_kitty<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        command: &[u8],
        forwarding: Forwarding,
    ) -> Ran {
        let (text, data) = match command.iter().position(|&byte| byte == b';') {
            Some(at) => (&command[..at], &command[at + 1..]),
            None => (command, &[][..]),
        };
        if let Some(transfer) = self.transfer.take() {
            let chunk = Controls::parse(text);
            let Some(bytes) = base64::decode(data) else {
                return Ran {
                    reply: kitty::reply(&transfer.controls, None, Err(kitty::BAD_BASE64)),
                    forward: None,
                };
            };
            let transfer = transfer.with_chunk(&bytes, self.longest_string);
            if chunk.more {
                self.transfer = Some(transfer);
                return Ran::default();
            }
            let data = match transfer.data {
                TransferData::Held(data) => Ok(data),
                TransferData::Dropped => Err(kitty::TOO_MUCH_DATA),
            };
            return Ran {
                reply: self.complete(term, &transfer.controls, data),
                forward: None,
            };
        }
        let controls = Controls::parse(text);
        let data = kitty::data(&controls, data);
        match data {
            // A transfer that the state of a shell host's terminal couldn't carry to a window
            // that connects ends at once, as one whose data passed the bound ends.
            Ok(Data::Direct(_))
                if controls.more && !Transfer::has_room(text, self.longest_string) =>
            {
                Ran {
                    reply: self.complete(term, &controls, Err(kitty::TOO_MUCH_DATA)),
                    forward: None,
                }
            }
            Ok(Data::Direct(bytes)) if controls.more => {
                let transfer = Transfer {
                    controls,
                    control_text: text.to_vec(),
                    data: TransferData::Held(Vec::new()),
                };
                self.transfer = Some(transfer.with_chunk(&bytes, self.longest_string));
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
                // An image goes once its last placement has left the terminal, which only a
                // look at the character cells tells.
                self.drop_unshown(term);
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
        let screen_end = grid.screen_lines() as i64;
        let screen_lines = 0..screen_end;
        let all_columns = 0..grid.columns();
        let cursor = grid.cursor.point;
        // The protocol counts columns and rows from 1.
        let column = (controls.x.max(1) - 1) as usize;
        let line = i64::from(controls.y.max(1)) - 1;
        // A cell that a program names can lie outside the screen, which holds no placement.
        let at = |lines: std::ops::Range<i64>, columns: std::ops::Range<usize>| {
            let clamped = |line: i64| line.clamp(0, screen_end) as i32;
            let lines = clamped(lines.start)..clamped(lines.end);
            let columns = columns.start..columns.end.min(grid.columns());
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
                let line = i64::from(cursor.line.0);
                let shown = at(line..line + 1, cursor.column.0..cursor.column.0 + 1);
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
}
