//! Links in a terminal's text, from `docs/design.md`, section "Mouse". This module is in the
//! shell: it reads the line under the pointer from the terminal, `links::at` finds the link in
//! it, the paint underlines it while the link modifier is held, and a click with the modifier
//! opens it.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use gpui::{Context, ModifiersChangedEvent, Pixels, Point, Window};

use super::TerminalView;
use super::mouse_events::modifiers;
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

impl TextLink {
    /// Whether the link covers the character cell at `point`.
    pub(super) fn covers(&self, point: character_cells::Point) -> bool {
        (self.start..=self.end).contains(&point)
    }
}

impl TerminalView {
    /// Shows or hides the link under the pointer when the link modifier goes down or up. The
    /// window sends the change only along the path of the keyboard, so only the terminal with
    /// the keyboard sees it.
    pub(super) fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The search row's field is inside the terminal's key context, and while it has the
        // keyboard a click on the text only gives the text the keyboard, so it shows no link.
        let position = (self.focus_handle.is_focused(window)
            && self
                .text_hitbox
                .as_ref()
                .is_some_and(|hitbox| hitbox.is_hovered(window)))
        .then(|| window.mouse_position() - self.text_origin);
        self.show_link(position, modifiers(event.modifiers), cx);
    }

    /// Whether the terminal shows a link under the pointer.
    #[cfg(test)]
    pub(crate) fn shows_link(&self) -> bool {
        self.shown_link.is_some()
    }

    /// Shows the link at `position`, relative to the top left corner of the text, while
    /// `modifiers` are the link modifier. `None` is a pointer off the text, or over the text of
    /// a terminal without the keyboard, where a click only focuses.
    pub(super) fn show_link(
        &mut self,
        position: Option<Point<Pixels>>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let position = position.filter(|_| links::is_link_modifier(modifiers, Platform::current()));
        let shown = match position {
            // The pointer still on the shown link keeps it, so a move along a link reads no
            // line. A move over other text with the modifier held reads one line per event.
            Some(position)
                if self
                    .shown_link
                    .as_ref()
                    .is_some_and(|link| link.covers(self.point_at(position).0)) =>
            {
                return;
            }
            Some(position) => self.link_at(position),
            None => None,
        };
        if shown != self.shown_link {
            self.shown_link = shown;
            cx.notify();
        }
    }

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
