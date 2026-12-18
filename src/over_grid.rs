//! What a window draws over the grid: at most one box over the window with where the keyboard
//! returns when it closes, and the preview with what opened it, from `docs/design.md`, sections
//! "Command palette", "Settings" and "Sidebar". This module is in the pure core. The
//! window hands each change to `OverGrid::apply` and gives the keyboard where it says.

use crate::command::Command;
use crate::grid::Direction;
use crate::keyboard::Keyboard;
use crate::preview::Place;

/// The box over the window and the preview of a window. `B` is the window's open box and `P` its
/// open preview, so the rules here hold whatever the window draws.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OverGrid<B, P> {
    boxes: Option<Boxes<B>>,
    preview: Option<Preview<P>>,
}

/// The preview while it is open, and what opened it.
#[derive(Clone, Debug, PartialEq)]
struct Preview<P> {
    preview: P,
    opener: Opener,
}

/// What opened the preview: a list, or a path in a terminal's text. It decides where the
/// keyboard goes when the preview closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opener {
    Sidebar,
    FileSearch,
    SearchInFiles,
    Terminal,
}

/// The open box, the box it took the place of, and where the keyboard was when the first of
/// a run of boxes opened.
#[derive(Clone, Debug, PartialEq)]
struct Boxes<B> {
    open: B,
    /// The box that comes back when `open` closes by Esc or its own result, as the palette
    /// comes back when "Choose theme" in its place closes.
    under: Option<B>,
    returns_to: Keyboard,
}

impl<B> Boxes<B> {
    /// The boxes, the open one first.
    fn into_closed(self) -> Vec<B> {
        std::iter::once(self.open).chain(self.under).collect()
    }
}

impl<B, P> Default for OverGrid<B, P> {
    fn default() -> Self {
        OverGrid {
            boxes: None,
            preview: None,
        }
    }
}

/// A change of what is drawn over the grid.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Transition<B, P> {
    /// A box opens, and the boxes that were open close.
    OpenBox(B),
    /// A box opens in place of the open box, which comes back when this one closes by Esc or
    /// its own result.
    OpenBoxInPlace(B),
    /// Esc or the box's own result closes the box. The box it took the place of comes back.
    CloseBox,
    /// A click beside the box closes it with the box it took the place of.
    ClickOutside,
    /// The preview opens in place of the one that was open, and a box closes.
    OpenPreview(P, Opener),
    /// Esc, a click on the veil or a command closes the preview.
    ClosePreview,
    /// A window command is about to run. The box closes, so the command runs from where the
    /// keyboard returns, as it does from the palette, and no box stays drawn without the
    /// keyboard. The preview closes next when the command would leave it drawn without the
    /// keyboard.
    Command(Command),
    /// A terminal leaves the grid. A box or the preview keeps the keyboard, because both are
    /// drawn over the window and keep it until they close. Otherwise the focused terminal gets
    /// it.
    TerminalLeaves,
    /// A terminal takes the keyboard: a new terminal, a restored one, or the terminal of a
    /// notification. The box and the preview over the window close, so neither stays drawn over
    /// the grid without the keyboard. The preview beside the grid stays.
    TerminalTakesKeyboard,
    /// The preview beside the grid goes over the window, because the window no longer has room
    /// for it beside the grid. A terminal that has the keyboard gives it to the preview, as a
    /// move over the window does, because the preview now covers it.
    PreviewGoesOverGrid,
}

/// Where the keyboard is outside the boxes, whether the sidebar is shown, and where the
/// preview shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyboardAt {
    /// The part that has the keyboard, `Keyboard::Grid` while a box has it.
    pub(crate) keyboard: Keyboard,
    pub(crate) sidebar_shown: bool,
    /// Where the open preview shows, and over the window while none is open.
    pub(crate) preview_place: Place,
    /// Whether the window itself has the keyboard and none of its parts does, as after a press
    /// on the Shelf from an open field. `keyboard` is `Keyboard::Grid` then.
    pub(crate) window_has_it: bool,
}

/// Where the keyboard goes after a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyboardTo {
    Stay,
    Box,
    Terminal,
    /// The sidebar as it is, which a box that closes gives the keyboard back to.
    Sidebar,
    /// The sidebar with its first entry selected when none is, as a preview that closes gives
    /// it, so the keyboard comes back as it does by the sidebar's own keys.
    SidebarSelecting,
    Preview,
}

/// What a transition asks of the window besides the new state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outcome<B> {
    pub(crate) keyboard: KeyboardTo,
    /// The boxes that closed, so the window undoes what each showed outside its box.
    pub(crate) closed: Vec<B>,
}

impl<B> Outcome<B> {
    fn new(keyboard: KeyboardTo, closed: Vec<B>) -> Self {
        Outcome { keyboard, closed }
    }

    /// Nothing changes.
    fn stay() -> Self {
        Outcome {
            keyboard: KeyboardTo::Stay,
            closed: Vec::new(),
        }
    }
}

impl<B, P> OverGrid<B, P> {
    /// The state after `transition`, with `at` where the keyboard is, and what the window does.
    #[must_use]
    pub(crate) fn apply(self, transition: Transition<B, P>, at: KeyboardAt) -> (Self, Outcome<B>) {
        match transition {
            Transition::OpenBox(open) => self.open_new_box(open, at),
            Transition::OpenBoxInPlace(open) => match self.boxes {
                Some(Boxes {
                    open: replaced,
                    under,
                    returns_to,
                }) => {
                    let state = OverGrid {
                        boxes: Some(Boxes {
                            open,
                            under: Some(replaced),
                            returns_to,
                        }),
                        preview: self.preview,
                    };
                    (
                        state,
                        Outcome::new(KeyboardTo::Box, under.into_iter().collect()),
                    )
                }
                None => self.open_new_box(open, at),
            },
            Transition::CloseBox => match self.boxes {
                Some(Boxes {
                    open,
                    under: Some(under),
                    returns_to,
                }) => {
                    let state = OverGrid {
                        boxes: Some(Boxes {
                            open: under,
                            under: None,
                            returns_to,
                        }),
                        preview: self.preview,
                    };
                    (state, Outcome::new(KeyboardTo::Box, vec![open]))
                }
                boxes => OverGrid { boxes, ..self }.close_boxes(at),
            },
            Transition::ClickOutside => self.close_boxes(at),
            Transition::OpenPreview(preview, opener) => {
                let closed = self.boxes.map_or_default(Boxes::into_closed);
                let state = OverGrid {
                    boxes: None,
                    preview: Some(Preview { preview, opener }),
                };
                (state, Outcome::new(KeyboardTo::Preview, closed))
            }
            Transition::ClosePreview => self.close_preview(at),
            Transition::Command(command) => {
                let (state, closing) = self.close_boxes(at);
                let keyboard = match closing.keyboard {
                    KeyboardTo::Stay | KeyboardTo::Box => at.keyboard,
                    KeyboardTo::Terminal => Keyboard::Grid,
                    KeyboardTo::Sidebar | KeyboardTo::SidebarSelecting => Keyboard::Sidebar,
                    KeyboardTo::Preview => Keyboard::Preview,
                };
                if state.preview.is_none() || !closes_preview(command, keyboard, at.preview_place) {
                    return (state, closing);
                }
                let (state, outcome) = state.close_preview(KeyboardAt { keyboard, ..at });
                (state, Outcome::new(outcome.keyboard, closing.closed))
            }
            Transition::TerminalLeaves => {
                let keeps = self.boxes.is_some() || at.keyboard == Keyboard::Preview;
                let keyboard = if keeps {
                    KeyboardTo::Stay
                } else {
                    KeyboardTo::Terminal
                };
                (self, Outcome::new(keyboard, Vec::new()))
            }
            Transition::TerminalTakesKeyboard => {
                let closed = self.boxes.map_or_default(Boxes::into_closed);
                let preview = match at.preview_place {
                    Place::Beside => self.preview,
                    Place::Over => None,
                };
                (
                    OverGrid {
                        boxes: None,
                        preview,
                    },
                    Outcome::new(KeyboardTo::Terminal, closed),
                )
            }
            Transition::PreviewGoesOverGrid => self.preview_goes_over_grid(at),
        }
    }

    /// The preview goes over the window. The keyboard leaves the terminals it covers: a terminal
    /// that has it gives it to the preview, and a box that would give it back to a terminal
    /// gives it to the preview.
    fn preview_goes_over_grid(self, at: KeyboardAt) -> (Self, Outcome<B>) {
        if self.preview.is_none() {
            return (self, Outcome::stay());
        }
        let Some(boxes) = self.boxes else {
            let keyboard = match at.keyboard {
                Keyboard::Grid => KeyboardTo::Preview,
                Keyboard::Sidebar | Keyboard::Preview => KeyboardTo::Stay,
            };
            return (self, Outcome::new(keyboard, Vec::new()));
        };
        let returns_to = match boxes.returns_to {
            Keyboard::Grid => Keyboard::Preview,
            Keyboard::Sidebar | Keyboard::Preview => boxes.returns_to,
        };
        let state = OverGrid {
            boxes: Some(Boxes {
                returns_to,
                ..boxes
            }),
            preview: self.preview,
        };
        (state, Outcome::stay())
    }

    /// Opens `open` and closes the boxes that were open. The keyboard returns where the first
    /// box of the run opened from.
    fn open_new_box(self, open: B, at: KeyboardAt) -> (Self, Outcome<B>) {
        let returns_to = self.keyboard(at.keyboard);
        let closed = self.boxes.map_or_default(Boxes::into_closed);
        let state = OverGrid {
            boxes: Some(Boxes {
                open,
                under: None,
                returns_to,
            }),
            preview: self.preview,
        };
        (state, Outcome::new(KeyboardTo::Box, closed))
    }

    /// Closes the open box with the box it took the place of, and gives the keyboard back.
    fn close_boxes(self, at: KeyboardAt) -> (Self, Outcome<B>) {
        let Some(boxes) = self.boxes else {
            return (self, Outcome::stay());
        };
        let state = OverGrid {
            boxes: None,
            preview: self.preview,
        };
        let keyboard = state.back_to(boxes.returns_to, at.sidebar_shown);
        (state, Outcome::new(keyboard, boxes.into_closed()))
    }

    /// Closes the preview. The keyboard goes to the sidebar or the focused terminal, as
    /// `returns_to_sidebar` says, and stays in a box that is open over the preview. Beside the
    /// grid it also stays in the terminal or the sidebar that has it, because the preview
    /// covered neither, and goes to the focused terminal from the window itself.
    fn close_preview(self, at: KeyboardAt) -> (Self, Outcome<B>) {
        let Some(preview) = self.preview else {
            return (self, Outcome::stay());
        };
        let keyboard = if self.boxes.is_some() {
            KeyboardTo::Stay
        } else {
            match (at.keyboard, at.preview_place) {
                (Keyboard::Grid, Place::Beside) if at.window_has_it => KeyboardTo::Terminal,
                (Keyboard::Grid | Keyboard::Sidebar, Place::Beside) => KeyboardTo::Stay,
                (Keyboard::Grid | Keyboard::Sidebar, Place::Over)
                | (Keyboard::Preview, Place::Over | Place::Beside) => {
                    if returns_to_sidebar(at, preview.opener) {
                        KeyboardTo::SidebarSelecting
                    } else {
                        KeyboardTo::Terminal
                    }
                }
            }
        };
        let state = OverGrid {
            boxes: self.boxes,
            preview: None,
        };
        (state, Outcome::new(keyboard, Vec::new()))
    }

    /// Where the keyboard is with `focus` where GPUI has it outside the boxes. While a box has
    /// it, this is where it returns when the box closes.
    pub(crate) fn keyboard(&self, focus: Keyboard) -> Keyboard {
        self.boxes.as_ref().map_or(focus, |boxes| boxes.returns_to)
    }

    /// The open box.
    pub(crate) fn open_box(&self) -> Option<&B> {
        self.boxes.as_ref().map(|boxes| &boxes.open)
    }

    /// Whether the open box took the place of another, which comes back when it closes.
    #[cfg(test)]
    pub(crate) fn is_in_place(&self) -> bool {
        self.boxes
            .as_ref()
            .is_some_and(|boxes| boxes.under.is_some())
    }

    /// The open preview.
    pub(crate) fn preview(&self) -> Option<&P> {
        self.preview.as_ref().map(|open| &open.preview)
    }

    /// Where the keyboard goes back to when the boxes close: to `was`, where it was when the
    /// first of them opened, unless that part closed in the meantime, and then to the focused
    /// terminal.
    fn back_to(&self, was: Keyboard, sidebar_shown: bool) -> KeyboardTo {
        match was {
            Keyboard::Sidebar if sidebar_shown => KeyboardTo::Sidebar,
            Keyboard::Preview if self.preview.is_some() => KeyboardTo::Preview,
            Keyboard::Grid | Keyboard::Sidebar | Keyboard::Preview => KeyboardTo::Terminal,
        }
    }
}

/// Whether the sidebar gets the keyboard when the preview closes: the sidebar has it already,
/// or the preview opened from it and the sidebar is still shown. Otherwise the focused terminal
/// gets it. A command that closes the preview from the sidebar then runs from the sidebar.
fn returns_to_sidebar(at: KeyboardAt, opener: Opener) -> bool {
    match (at.keyboard, opener) {
        (
            Keyboard::Sidebar,
            Opener::Sidebar | Opener::FileSearch | Opener::SearchInFiles | Opener::Terminal,
        ) => true,
        (Keyboard::Grid | Keyboard::Preview, Opener::Sidebar) => at.sidebar_shown,
        (
            Keyboard::Grid | Keyboard::Preview,
            Opener::FileSearch | Opener::SearchInFiles | Opener::Terminal,
        ) => false,
    }
}

/// Whether a command closes an open preview in `place` before it runs, with `keyboard` where
/// the keyboard is. The preview beside the grid covers no terminal, so no command closes it.
/// Over the grid, a command that changes the arrangement or moves the keyboard to a terminal or
/// the sidebar closes it, because the preview covers the grid and would stay drawn without
/// the keyboard. While the sidebar has the keyboard, Focus right, hiding the sidebar and
/// leaving the sidebar give it to a terminal, so they close the preview too. The focus keys do
/// nothing in the preview, and the other commands act on the preview's file, open a box that
/// returns to it, or leave the keyboard where it is (`docs/design.md`, Keyboard). "Open in
/// editor", "New terminal here", "New terminal in folder…", "Open the config file" and a
/// restore close the preview once their terminal takes the keyboard
/// (`Transition::TerminalTakesKeyboard`): the first two act on the preview's file, a cancelled
/// folder dialog opens nothing, and every way of restoring ends there.
fn closes_preview(command: Command, keyboard: Keyboard, place: Place) -> bool {
    if place == Place::Beside {
        return false;
    }
    match command {
        Command::Focus(direction) => match keyboard {
            Keyboard::Sidebar => direction == Direction::Right,
            // A terminal has the keyboard while the preview is drawn, so any move ends that.
            Keyboard::Grid => true,
            Keyboard::Preview => false,
        },
        Command::ToggleSidebar => keyboard == Keyboard::Sidebar,
        Command::NewTerminal
        | Command::SplitSideBySide
        | Command::SplitOneAboveTheOther
        | Command::CloseTerminal
        | Command::ReopenClosedTerminal
        | Command::Swap(_)
        | Command::Resize(_)
        | Command::DistributeEvenly
        | Command::MinimizeTerminal
        | Command::ZoomTerminal
        | Command::RenameTerminal
        | Command::ShowFileTree
        | Command::ShowChangesList
        // The sidebar's own key, so the sidebar has the keyboard when it runs.
        | Command::SidebarLeave => true,
        Command::CommandPalette
        | Command::IncreaseFontSize
        | Command::DecreaseFontSize
        | Command::ResetFontSize
        | Command::SwitchLightAndDark
        | Command::FollowSystemAppearance
        | Command::ToggleFullScreen
        | Command::Settings
        | Command::ChooseTheme
        | Command::ShowWelcome
        | Command::ShowKeys
        | Command::ShowPreviewBeside
        | Command::ShowPreviewOver
        | Command::OpenConfig
        | Command::NewTerminalInFolder
        | Command::RestoreMinimized(_)
        | Command::Copy
        | Command::Paste
        | Command::SelectAll
        | Command::Find
        | Command::ClearScrollback
        | Command::ScrollPageUp
        | Command::ScrollPageDown
        | Command::ScrollToTop
        | Command::ScrollToBottom
        | Command::NewWindow
        | Command::About
        | Command::Quit
        | Command::EndAllAndQuit
        | Command::ShowIgnoredFiles
        | Command::CloseAllFolders
        | Command::FindFile
        | Command::SearchInFiles
        | Command::CopyPath
        | Command::OpenInEditor
        | Command::NewTerminalHere
        | Command::ShowInFileManager
        | Command::OpenWithDefaultApp
        | Command::SidebarSelectNext
        | Command::SidebarSelectPrevious
        | Command::SidebarOpenFolder
        | Command::SidebarCloseFolder
        | Command::SidebarOpenEntry
        | Command::PaletteSelectNext
        | Command::PaletteSelectPrevious
        | Command::PaletteRun
        | Command::PaletteDismiss
        | Command::PaletteOtherAppearance
        | Command::PaletteNextScope
        | Command::PalettePreviousScope
        | Command::ClosePreview
        | Command::ToggleMarkdownSource
        | Command::ToggleSideBySideDiff => false,
    }
}

#[cfg(test)]
mod tests;
