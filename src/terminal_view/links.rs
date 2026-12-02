//! Links in a terminal's text, from `docs/design.md`, section "Mouse". This module is in the
//! shell: it reads the line under the pointer from the terminal, `links::at` finds the link in
//! it, a background task checks that a path names a file, the paint underlines the link while
//! the link modifier is held, and a click with the modifier opens it.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use gpui::{AppContext as _, Context, ModifiersChangedEvent, Pixels, Point, Task, Window};

use super::mouse_events::modifiers;
use super::{TerminalEvent, TerminalView};
use crate::character_cells::{self, Column, Line};
use crate::command::Platform;
use crate::keys::Modifiers;
use crate::links::{self, Character, Places, Target};
use crate::preview;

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
    pub(super) fn has_character_cell(&self, point: character_cells::Point) -> bool {
        (self.start..=self.end).contains(&point)
    }
}

/// A path under the pointer whose check, whether it names a file, runs or has run.
pub(super) struct FileCheck {
    /// The path, which the paint shows once the check finds a file.
    link: TextLink,
    _task: Task<()>,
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
        self.show_link_at_pointer(event.modifiers, window, cx);
    }

    /// Shows the link under the pointer while the `held` modifiers are the link modifier. The
    /// terminal calls it also when it gets the keyboard, because the first click on it only
    /// focuses it, and the modifier held then sends no change.
    pub(super) fn show_link_at_pointer(
        &mut self,
        held: gpui::Modifiers,
        window: &Window,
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
        self.show_link(position, modifiers(held), cx);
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
        let Some(position) =
            position.filter(|_| links::is_link_modifier(modifiers, Platform::current()))
        else {
            self.file_check = None;
            self.set_shown_link(None, cx);
            return;
        };
        // The pointer still on the shown link keeps it, so a move along a link reads no line.
        // A move over other text with the modifier held reads one line per event.
        let pointer = self.point_at(position).0;
        if self
            .shown_link
            .as_ref()
            .is_some_and(|link| link.has_character_cell(pointer))
        {
            return;
        }
        let Some(link) = self.link_at(position) else {
            self.file_check = None;
            self.set_shown_link(None, cx);
            return;
        };
        match &link.target {
            Target::Url(_) => {
                self.file_check = None;
                self.set_shown_link(Some(link), cx);
            }
            Target::File(_) => self.check_file(link, cx),
        }
    }

    /// Checks off the main thread whether the path of `link` names a file, and shows the link
    /// when it does. The last path checked isn't checked again while the pointer stays on it,
    /// so a move along a path that names no file reads the file system once.
    fn check_file(&mut self, link: TextLink, cx: &mut Context<Self>) {
        if self
            .file_check
            .as_ref()
            .is_some_and(|check| check.link == link)
        {
            return;
        }
        self.set_shown_link(None, cx);
        let target = link.target.clone();
        let task = cx.spawn(async move |this, cx| {
            let is_link = cx
                .background_spawn(async move { links::is_link(&target, preview::found) })
                .await;
            // The update fails only once the terminal is gone, and then nothing shows the link.
            this.update(cx, |this, cx| {
                let checked = this.file_check.as_ref().map(|check| check.link.clone());
                if is_link {
                    this.set_shown_link(checked, cx);
                }
            })
            .ok();
        });
        self.file_check = Some(FileCheck { link, _task: task });
    }

    /// Shows `link`, or no link, and paints again when that changes.
    fn set_shown_link(&mut self, link: Option<TextLink>, cx: &mut Context<Self>) {
        if link != self.shown_link {
            self.shown_link = link;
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
        // A path is a link once the check has found its file, and the paint shows it.
        let is_shown = self.shown_link.as_ref() == Some(&link);
        match link.target {
            Target::Url(url) => cx.open_url(&url),
            Target::File(path) if is_shown => cx.emit(TerminalEvent::OpenFile(path)),
            Target::File(_) => return false,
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
                        symbol: cell.c,
                        hyperlink: cell.hyperlink(),
                    };
                    (point, character)
                })
            })
            .unzip();
        drop(term);
        // The pointer on the spacer of a wide character is on the wide character.
        let index = points.iter().rposition(|&point| point <= pointer)?;
        let folder = self.pty.folder();
        let home = crate::window::home_folder();
        let places = Places {
            folder: folder.as_deref(),
            home: &home,
        };
        let link = links::at(&characters, index, &places)?;
        Some(TextLink {
            target: link.target,
            start: points[link.characters.start],
            end: points[link.characters.end - 1],
        })
    }
}
