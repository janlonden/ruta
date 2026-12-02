//! Links in a terminal's text, from `docs/design.md`, section "Mouse". This module is in the
//! shell: it reads the line under the pointer from the terminal, `links::at` finds the link in
//! it, and a click with the link modifier opens it.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use gpui::{Context, Pixels, Point};

use super::TerminalView;
use crate::character_cells::{self, Column, Line};
use crate::command::Platform;
use crate::keys::Modifiers;
use crate::links::{self, Character, Target};

/// A link in the terminal's text, with the character cells it covers.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TextLink {
    /// What the link opens.
    pub(super) target: Target,
    /// The link's first character cell.
    pub(super) start: character_cells::Point,
    /// The link's last character cell. A link that wraps ends on a later line than it starts.
    pub(super) end: character_cells::Point,
}

impl TerminalView {
    /// Opens the link at `position`, relative to the top left corner of the text, when
    /// `modifiers` are the link modifier. Returns whether a link opened.
    pub(super) fn open_link(
        &mut self,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        if !links::is_link_modifier(modifiers, Platform::current()) {
            return false;
        }
        let Some(link) = self.link_at(position) else {
            return false;
        };
        match link.target {
            Target::Url(url) => cx.open_url(&url),
        }
        true
    }

    /// The link at `position`, relative to the top left corner of the text. The line that
    /// `links::at` reads goes on across the lines of the screen that it wraps onto.
    pub(super) fn link_at(&self, position: Point<Pixels>) -> Option<TextLink> {
        let (pointer, _) = self.point_at(position);
        let term = self.pty.term().lock();
        let first = term.line_search_left(pointer).line;
        let last = term.line_search_right(pointer).line;
        let columns = term.columns();
        let grid = term.grid();
        let (points, characters): (Vec<_>, Vec<_>) = (first.0..=last.0)
            .flat_map(|line| {
                (0..columns)
                    .map(move |column| character_cells::Point::new(Line(line), Column(column)))
            })
            .filter_map(|point| {
                let cell = &grid[point];
                let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
                (!cell.flags.intersects(spacer)).then(|| {
                    let character = Character {
                        c: cell.c,
                        hyperlink: cell.hyperlink(),
                    };
                    (point, character)
                })
            })
            .unzip();
        drop(term);
        // The pointer on the spacer of a wide character is on the wide character.
        let index = points.iter().rposition(|&point| point <= pointer)?;
        let link = links::at(&characters, index)?;
        Some(TextLink {
            target: link.target,
            start: points[link.characters.start],
            end: points[link.characters.end - 1],
        })
    }
}
