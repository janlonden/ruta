//! What a launch restores, from `docs/design.md`, section "Windows and quitting": each window's
//! bounds, arrangement, folders, renames and sidebar, and the change to the font size. This
//! module is in the pure core, and `saved/file.rs` in the edge reads and writes the JSON file
//! in the platform's state folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::arrangement::Arrangement;
use crate::grid::{GridSize, Rect, TerminalId};
use crate::sidebar::SidebarState;

mod file;

pub(crate) use file::{default_path, load, save};

/// One window as the state file holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedWindow {
    /// Where the window was on screen, in pixels.
    pub(crate) bounds: Option<WindowBounds>,
    /// The grid that `terminals` lie on. Files from before it was saved have none, and a
    /// grid that is no `GridSize` is dropped, so its window still opens.
    #[serde(default, deserialize_with = "grid_size")]
    pub(crate) grid: Option<GridSize>,
    /// The terminals on the grid.
    pub(crate) terminals: Vec<SavedTerminal>,
    /// The minimized terminals in the order of the minimized bar.
    pub(crate) minimized: Vec<SavedTerminal>,
    /// The position of the focused terminal in `terminals`.
    pub(crate) focused: Option<usize>,
    /// Files from before it was saved have none, and get the sidebar of a new window.
    #[serde(default)]
    pub(crate) sidebar: SidebarState,
}

impl SavedWindow {
    /// A window's arrangement and sidebar as a launch would restore them. `folder` gives a
    /// terminal's folder, and the arrangement gives its rename.
    pub(crate) fn new(
        arrangement: &Arrangement,
        bounds: Option<WindowBounds>,
        sidebar: SidebarState,
        mut folder: impl FnMut(TerminalId) -> PathBuf,
    ) -> SavedWindow {
        let mut save = |id: TerminalId, rect: Rect| SavedTerminal {
            rect,
            folder: folder(id),
            name: arrangement
                .status(id)
                .and_then(|status| status.name().map(str::to_string)),
        };
        let on_grid: Vec<(TerminalId, Rect)> = arrangement.grid().terminals().collect();
        let focused = on_grid
            .iter()
            .position(|(id, _)| Some(*id) == arrangement.focused());
        let terminals = on_grid
            .into_iter()
            .map(|(id, rect)| save(id, rect))
            .collect();
        let minimized = arrangement
            .minimized()
            .into_iter()
            .filter_map(|id| Some(save(id, arrangement.minimized_rect(id)?)))
            .collect();
        SavedWindow {
            bounds,
            grid: Some(arrangement.grid().size()),
            terminals,
            minimized,
            focused,
            sidebar,
        }
    }

    /// The window's arrangement on a grid of `size`, with the terminals to start. The
    /// rectangles scale from the saved grid to `size`.
    /// The terminals get the ids 1, 2, 3 and so on, first those on the grid and then the
    /// minimized ones. A terminal whose folder `is_folder` denies starts in `home`. A window
    /// with a rectangle outside its saved grid comes from a damaged state file and opens one
    /// terminal in `home`, as a first launch does.
    pub(crate) fn rebuild(
        &self,
        size: GridSize,
        home: &Path,
        is_folder: impl Fn(&Path) -> bool,
    ) -> Restored {
        if !self.lies_in_its_grid() {
            return first_launch(size, home);
        }
        let ids = (1..).map(TerminalId);
        let on_grid: Vec<(TerminalId, &SavedTerminal)> = ids.zip(&self.terminals).collect();
        let minimized: Vec<(TerminalId, &SavedTerminal)> = (on_grid.len() as u64 + 1..)
            .map(TerminalId)
            .zip(&self.minimized)
            .collect();
        let focused = self.focused.and_then(|index| Some(on_grid.get(index)?.0));
        let rects = on_grid.iter().map(|(id, saved)| (*id, saved.rect));
        // On the saved grid the rectangles fit, and changing the size scales them.
        let scaled = self.grid.and_then(|saved| {
            Arrangement::with_terminals(saved, rects.clone(), focused)
                .ok()?
                .set_grid_size(size)
                .ok()
        });
        let arrangement = scaled
            .or_else(|| Arrangement::with_terminals(size, rects.clone(), focused).ok())
            .unwrap_or_else(|| {
                let scaled = rects.map(|(id, rect)| (id, self.rect_on(rect, size)));
                open_one_by_one(size, scaled, focused)
            })
            .with_minimized(
                minimized
                    .iter()
                    .map(|(id, terminal)| (*id, self.rect_on(terminal.rect, size))),
            );
        let terminals = on_grid
            .iter()
            .chain(&minimized)
            .map(|(id, saved)| RestoredTerminal {
                id: *id,
                folder: if is_folder(&saved.folder) {
                    saved.folder.clone()
                } else {
                    home.to_path_buf()
                },
                name: saved.name.clone(),
            })
            .collect();
        Restored {
            arrangement,
            terminals,
        }
    }

    /// Whether every rectangle lies on the saved grid, or on the largest grid when the file
    /// has no saved grid. Every rectangle that the grid and the arrangement get from the
    /// state file passes this check, so their edges can't overflow a `u16`.
    fn lies_in_its_grid(&self) -> bool {
        let grid = self.grid.unwrap_or(GridSize::LARGEST);
        self.terminals
            .iter()
            .chain(&self.minimized)
            .all(|terminal| terminal.rect.lies_in(grid))
    }

    /// The saved rectangle `rect` scaled from the saved grid to a grid of `size`, or as it
    /// is when the file has no saved grid.
    fn rect_on(&self, rect: Rect, size: GridSize) -> Rect {
        self.grid.map_or(rect, |saved| rect.scaled(saved, size))
    }
}

/// The columns and rows of a saved grid, before `GridSize::new` checks them.
#[derive(Deserialize)]
struct SavedGridSize {
    columns: u16,
    rows: u16,
}

/// The saved grid in `deserializer`, or `None` when it is missing or no `GridSize`.
fn grid_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<GridSize>, D::Error> {
    let saved = Option::<SavedGridSize>::deserialize(deserializer)?;
    Ok(saved.and_then(|saved| GridSize::new(saved.columns, saved.rows)))
}

/// The window of a first launch on a grid of `size`: one terminal in `home`.
fn first_launch(size: GridSize, home: &Path) -> Restored {
    let (arrangement, id) = Arrangement::new(size)
        .open()
        .expect("an empty grid has room for one terminal, as `GridSize::new` checks");
    Restored {
        arrangement,
        terminals: vec![RestoredTerminal {
            id,
            folder: home.to_path_buf(),
            name: None,
        }],
    }
}

/// Opens the terminals as new terminals when a grid of `size` refuses their rectangles,
/// both scaled from the saved grid and as saved. That happens when the terminals don't fit
/// `size` at their smallest size, or when a file without a saved grid holds rectangles that
/// `size` doesn't fit. Once the grid refuses one, it and the rest go to the minimized bar.
/// The ids must count up from 1, as `Arrangement::open` gives them.
fn open_one_by_one(
    size: GridSize,
    terminals: impl IntoIterator<Item = (TerminalId, Rect)>,
    focused: Option<TerminalId>,
) -> Arrangement {
    let empty = Arrangement::new(size);
    let (opened, refused) = terminals.into_iter().fold(
        (empty, Vec::new()),
        |(arrangement, mut refused), (id, rect)| {
            let opened = refused
                .is_empty()
                .then(|| arrangement.open().ok())
                .flatten();
            let (arrangement, opened_id) = match opened {
                Some((opened, opened_id)) => (opened, Some(opened_id)),
                None => (arrangement, None),
            };
            if opened_id != Some(id) {
                refused.push((id, rect));
            }
            (arrangement, refused)
        },
    );
    let arrangement = focused
        .and_then(|focused| opened.focus(focused))
        .unwrap_or(opened);
    arrangement.with_minimized(refused)
}

/// A saved window rebuilt for a launch.
#[derive(Debug)]
pub(crate) struct Restored {
    /// The terminals on the grid, the minimized ones and the focus.
    pub(crate) arrangement: Arrangement,
    /// Every terminal of the arrangement, on the grid or minimized.
    pub(crate) terminals: Vec<RestoredTerminal>,
}

/// A terminal to start for a restored window: an idle shell in `folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RestoredTerminal {
    /// The terminal in the arrangement.
    pub(crate) id: TerminalId,
    /// The folder its shell starts in.
    pub(crate) folder: PathBuf,
    /// The title given by a rename.
    pub(crate) name: Option<String>,
}

/// Where a window was on screen, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowBounds {
    /// The left side.
    pub(crate) x: f32,
    /// The top side.
    pub(crate) y: f32,
    /// The width of the content, without a title bar.
    pub(crate) width: f32,
    /// The height of the content, without a title bar.
    pub(crate) height: f32,
}

/// One terminal as the state file holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedTerminal {
    /// For a minimized terminal, the rectangle it covered before it was minimized.
    pub(crate) rect: Rect,
    /// The folder its shell was in.
    pub(crate) folder: PathBuf,
    /// The title given by a rename. The automatic title is not saved, because a launch
    /// starts idle shells.
    pub(crate) name: Option<String>,
}

const FILE_NAME: &str = "windows.json";

fn macos_path(home: Option<&Path>) -> Option<PathBuf> {
    Some(
        home?
            .join("Library/Application Support/ruta")
            .join(FILE_NAME),
    )
}

fn windows_path(local_app_data: Option<&Path>) -> Option<PathBuf> {
    Some(local_app_data?.join("ruta").join(FILE_NAME))
}

fn linux_path(home: Option<&Path>, state_home: Option<&Path>) -> Option<PathBuf> {
    // On Linux a path with a root is absolute. `is_absolute` also wants a drive on Windows,
    // and the rule is tested there too.
    let state_home = match state_home.filter(|folder| folder.has_root()) {
        Some(folder) => folder.to_path_buf(),
        None => home?.join(".local/state"),
    };
    Some(state_home.join("ruta").join(FILE_NAME))
}

/// Everything the state file holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Saved {
    /// The windows, in the order a launch opens them.
    pub(crate) windows: Vec<SavedWindow>,
    /// The change that the font size commands made to `font.size`, in pixels. Files from
    /// before it was saved have none, which means 0.
    #[serde(default)]
    pub(crate) font_size_change: i32,
    /// Whether the user answered "Not now" to Ruta's offer to turn on Claude Code's bell,
    /// which hides the bell pill for good (`docs/design.md`, Claude Code's bell). Files
    /// from before it was saved have none, which means no answer.
    #[serde(default)]
    pub(crate) claude_bell_declined: bool,
}

impl Saved {
    /// The saved windows that have terminals, the font size change and the answer to the
    /// bell's offer in `text`, or `None` when `text` is not a state file.
    fn from_json(text: &str) -> Option<Saved> {
        let saved: Saved = serde_json::from_str(text).ok()?;
        let windows = saved
            .windows
            .into_iter()
            .filter(|window| !window.terminals.is_empty() || !window.minimized.is_empty())
            .collect();
        Some(Saved { windows, ..saved })
    }
}

#[cfg(test)]
pub(crate) mod tests;
