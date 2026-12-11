//! Links in a terminal's text, from `docs/design.md`, section "Mouse". This module is in the
//! shell: it reads the line under the pointer from the terminal, `links::at` finds the link in
//! it, `links::Hover` decides what shows, a background task checks which path names a file,
//! the paint underlines the link while the link modifier is held, and a click with the
//! modifier opens it.

use std::ops::Range;
use std::path::PathBuf;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use gpui::{AppContext as _, Context, ModifiersChangedEvent, Pixels, Point, Task, Window};

use super::mouse_events::modifiers;
use super::{TerminalEvent, TerminalView};
use crate::character_cells::{self, Column, Line};
use crate::command::Platform;
use crate::images;
use crate::keys::Modifiers;
use crate::links::{self, Character, Hover, Places, Target, TextLink};
use crate::menu::TextMenuLink;
use crate::preview;
use crate::pty::Pty;

/// The link modifier held by the terminal with the keyboard, since the pointer was first over
/// the text during the press.
pub(super) struct HeldModifier {
    /// What the pointer is on, or `None` while it is off the text.
    hover: Option<Hover>,
    /// The folders that a path resolves against. The terminal's folder takes system calls, so
    /// the view reads it once per press and not on each move, and a change of folder while the
    /// modifier is held counts from the next press (`docs/design.md`, Mouse).
    folders: Folders,
    /// The check whether one of the paths in `hover` names a file.
    _check: Option<Task<()>>,
}

/// The paths of a check that found a file, and the index of that file. The view keeps them
/// after the link modifier goes up, until the pointer leaves the path, because a path is a link
/// in the context menu when its check has finished before the right-click (`docs/design.md`,
/// Mouse).
pub(super) struct FoundPath {
    paths: Vec<TextLink>,
    file: usize,
}

impl FoundPath {
    /// Whether the pointer at `pointer` is on the path that names the file.
    fn is_at(&self, pointer: character_cells::Point) -> bool {
        self.paths
            .get(self.file)
            .is_some_and(|link| link.has_character_cell(pointer))
    }
}

/// The folders that a path in the text resolves against.
struct Folders {
    /// The terminal's folder, or `None` when the system doesn't say it.
    folder: Option<PathBuf>,
    home: PathBuf,
}

impl Folders {
    fn read(pty: &Pty) -> Folders {
        Folders {
            folder: pty.folder(),
            home: crate::window::home_folder(),
        }
    }

    fn places(&self) -> Places<'_> {
        Places {
            folder: self.folder.as_deref(),
            home: &self.home,
            platform: Platform::current(),
        }
    }
}

/// The characters of the line under the pointer and their character cells. The view keeps it
/// between reads, so a read allocates only for a line longer than the ones before.
#[derive(Default)]
pub(super) struct LineBuffer {
    points: Vec<character_cells::Point>,
    characters: Vec<Character>,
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
    #[cfg(all(test, unix))]
    pub(crate) fn shows_link(&self) -> bool {
        self.shown_link().is_some()
    }

    /// The link that the paint underlines.
    pub(super) fn shown_link(&self) -> Option<&TextLink> {
        self.held_modifier
            .as_ref()
            .and_then(|held| held.hover.as_ref())
            .and_then(Hover::shown)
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
        if let Some(found) = &self.found_path
            && !position.is_some_and(|position| found.is_at(self.point_at(position).0))
        {
            self.found_path = None;
        }
        if !links::is_link_modifier(modifiers, Platform::current()) {
            self.hide_link(cx);
            return;
        }
        let Some(position) = position else {
            self.leave_text(cx);
            return;
        };
        // A move that stays on the same link, path or character cell reads no line.
        let pointer = self.point_at(position).0;
        if self
            .held_modifier
            .as_ref()
            .and_then(|held| held.hover.as_ref())
            .is_some_and(|hover| hover.is_at(pointer))
        {
            return;
        }
        let was_shown = self.shown_link().is_some();
        let folders = self
            .held_modifier
            .take()
            .map_or_else(|| Folders::read(&self.pty), |held| held.folders);
        let hover = hover_at(&self.pty, &mut self.link_line, pointer, &folders.places());
        let check = hover.paths().map(|paths| check_paths(paths.to_vec(), cx));
        if was_shown || hover.shown().is_some() {
            cx.notify();
        }
        self.held_modifier = Some(HeldModifier {
            hover: Some(hover),
            folders,
            _check: check,
        });
    }

    /// Hides the link under the pointer and stops the check of a path once the pointer leaves
    /// the text with the link modifier held. The folders stay until the modifier goes up.
    fn leave_text(&mut self, cx: &mut Context<Self>) {
        let was_shown = self.shown_link().is_some();
        self.held_modifier = self.held_modifier.take().map(|held| HeldModifier {
            hover: None,
            folders: held.folders,
            _check: None,
        });
        if was_shown {
            cx.notify();
        }
    }

    /// Hides the link under the pointer, stops the check of a path and lets go of the folders,
    /// once the link modifier is up or the terminal loses the keyboard.
    pub(super) fn hide_link(&mut self, cx: &mut Context<Self>) {
        let was_shown = self.shown_link().is_some();
        self.held_modifier = None;
        if was_shown {
            cx.notify();
        }
    }

    /// Shows the path at index `file` of `paths` when their check found it names a file and the
    /// pointer is still on them.
    fn show_checked(&mut self, paths: &[TextLink], file: Option<usize>, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held_modifier else {
            return;
        };
        let Some(hover) = held
            .hover
            .as_ref()
            .and_then(|hover| hover.checked(paths, file))
        else {
            return;
        };
        held.hover = Some(hover);
        self.found_path = file.map(|file| FoundPath {
            paths: paths.to_vec(),
            file,
        });
        cx.notify();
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
        Self::open_target(link.target, cx);
        true
    }

    /// The link at `position`, relative to the top left corner of the text. A URL is a link at
    /// once, and a path once the check has found its file, also after the modifier went up.
    fn link_at(&mut self, position: Point<Pixels>) -> Option<TextLink> {
        let pointer = self.point_at(position).0;
        let hover = match &self.held_modifier {
            Some(HeldModifier {
                hover: Some(hover), ..
            }) if hover.is_at(pointer) => return hover.shown().cloned(),
            Some(held) => hover_at(
                &self.pty,
                &mut self.link_line,
                pointer,
                &held.folders.places(),
            ),
            None => hover_at(
                &self.pty,
                &mut self.link_line,
                pointer,
                &Folders::read(&self.pty).places(),
            ),
        };
        // The same paths at the pointer mean the text is as it was when the check found the
        // file.
        self.found_path
            .as_ref()
            .and_then(|found| hover.checked(&found.paths, Some(found.file)))
            .unwrap_or(hover)
            .shown()
            .cloned()
    }

    /// The link at `position`, relative to the top left corner of the text, for the context
    /// menu, with its characters as the text shows them.
    pub(super) fn menu_link_at(&mut self, position: Point<Pixels>) -> Option<TextMenuLink> {
        let link = self.link_at(position)?;
        let text = self
            .pty
            .term()
            .lock()
            .bounds_to_string(link.start, link.end);
        Some(TextMenuLink {
            target: link.target,
            text,
        })
    }

    /// Opens `target`: a URL goes to the system, and a file opens in the preview.
    pub(crate) fn open_target(target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Url(url) => cx.open_url(&url),
            Target::File { path, position } => {
                cx.emit(TerminalEvent::OpenFile { path, position });
            }
        }
    }
}

/// Checks off the main thread, in one batch, which of `paths` is the first to name a file, and
/// shows it when the pointer is still on the paths.
fn check_paths(paths: Vec<TextLink>, cx: &mut Context<TerminalView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let (paths, file) = cx
            .background_spawn(async move {
                let file = links::first_link(paths.iter().map(|path| &path.target), preview::found);
                (paths, file)
            })
            .await;
        // The update fails only once the terminal is gone, and then nothing shows the link.
        this.update(cx, |this, cx| this.show_checked(&paths, file, cx))
            .ok();
    })
}

/// What the pointer at `pointer` is on. The line that `links::at` reads goes on across the lines
/// of the screen that it wraps onto, and `line` holds it.
fn hover_at(
    pty: &Pty,
    line: &mut LineBuffer,
    pointer: character_cells::Point,
    places: &Places,
) -> Hover {
    let term = pty.term().lock();
    let first = term.line_search_left(pointer).line;
    let last = term.line_search_right(pointer).line;
    let columns = term.columns();
    let grid = term.grid();
    let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    line.points.clear();
    line.characters.clear();
    // The loop fills the view's buffer in place, because a read runs on mouse moves with the
    // link modifier held (`docs/rust-standards.md`, "Ownership and speed").
    for point in (first.0..=last.0).flat_map(|number| {
        (0..columns).map(move |column| character_cells::Point::new(Line(number), Column(column)))
    }) {
        let cell = &grid[point];
        if !cell.flags.intersects(spacer) {
            line.points.push(point);
            line.characters.push(Character {
                symbol: cell.c,
                // A placement's mark is a hyperlink to alacritty, and no link to the user.
                hyperlink: cell.hyperlink().filter(|link| !images::is_mark(link)),
            });
        }
    }
    drop(term);
    // The pointer on the spacer of a wide character is on the wide character.
    let Some(candidates) = line
        .points
        .iter()
        .rposition(|&point| point <= pointer)
        .and_then(|index| links::at(&line.characters, index, places))
    else {
        return Hover::Text(pointer);
    };
    let cells = |characters: &Range<usize>| {
        (
            line.points[characters.start],
            line.points[characters.end - 1],
        )
    };
    let links = candidates
        .links
        .into_iter()
        .map(|link| {
            let (start, end) = cells(&link.characters);
            TextLink {
                target: link.target,
                start,
                end,
            }
        })
        .collect();
    let (first, last) = cells(&candidates.characters);
    Hover::new(pointer, links, first..=last)
}
