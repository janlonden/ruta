//! What a launch restores, from `docs/design.md`, section "Windows and quitting": each window's
//! bounds, arrangement, folders, renames and sidebar, and the change to the font size. This
//! module is in the pure core, and `saved/file.rs` in the edge reads and writes the JSON file
//! in the platform's state folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::arrangement::Arrangement;
use crate::grid::{CellShape, GridSize, Rect, TerminalId};
use crate::preview::{DiffForm, Place};
use crate::shell_host::{HostId, RunningShells, ShellId, file_name};
use crate::sidebar::SidebarState;

mod file;
mod ready;

pub(crate) use file::{Writer, default_path, load};
pub(crate) use ready::{ReadyStart, files_to_read, ready};
// The app writes through `Writer`, and the window tests, which need a POSIX shell, write their
// files with `save`.
#[cfg(test)]
pub(crate) use file::save;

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
    /// The minimized terminals in the order of the Shelf.
    pub(crate) minimized: Vec<SavedTerminal>,
    /// The position of the focused terminal in `terminals`.
    pub(crate) focused: Option<usize>,
    /// Files from before it was saved have none, and get the sidebar of a new window.
    #[serde(default)]
    pub(crate) sidebar: SidebarState,
}

impl SavedWindow {
    /// A window's arrangement and sidebar as a launch would restore them. `folder` gives a
    /// terminal's folder, `shell` the shell of the shell host that it shows, and the
    /// arrangement gives its rename.
    pub(crate) fn new(
        arrangement: &Arrangement,
        bounds: Option<WindowBounds>,
        sidebar: SidebarState,
        mut folder: impl FnMut(TerminalId) -> PathBuf,
        shell: impl Fn(TerminalId) -> Option<ShellId>,
    ) -> SavedWindow {
        let mut save = |id: TerminalId, rect: Rect| SavedTerminal {
            rect,
            folder: folder(id),
            name: arrangement
                .status(id)
                .and_then(|status| status.name().map(str::to_string)),
            shell: shell(id),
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
                start: saved
                    .shell
                    .map_or(TerminalStart::EMPTY, TerminalStart::Running),
            })
            .collect();
        Restored {
            arrangement,
            terminals,
            home: home.to_path_buf(),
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
        .open(CellShape::SQUARE)
        .expect("an empty grid has room for one terminal, as `GridSize::new` checks");
    Restored {
        arrangement,
        terminals: vec![RestoredTerminal {
            id,
            folder: home.to_path_buf(),
            name: None,
            start: TerminalStart::EMPTY,
        }],
        home: home.to_path_buf(),
    }
}

/// Opens the terminals as new terminals when a grid of `size` refuses their rectangles,
/// both scaled from the saved grid and as saved. That happens when the terminals don't fit
/// `size` at their smallest size, or when a file without a saved grid holds rectangles that
/// `size` doesn't fit. Once the grid refuses one, it and the rest go to the Shelf.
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
                .then(|| arrangement.open(CellShape::SQUARE).ok())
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

/// A saved window rebuilt for a launch. `S` is what a terminal starts with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Restored<S = TerminalStart> {
    /// The terminals on the grid, the minimized ones and the focus.
    pub(crate) arrangement: Arrangement,
    /// Every terminal of the arrangement, on the grid or minimized.
    pub(crate) terminals: Vec<RestoredTerminal<S>>,
    /// The folder of a terminal that shows a shell the saved file didn't list.
    home: PathBuf,
}

impl Restored {
    /// A window with no terminals on a grid of `size`, for the shells that the saved file
    /// doesn't list when it has no window. `home` is the folder their terminals record.
    pub(crate) fn empty(size: GridSize, home: &Path) -> Restored {
        Restored {
            arrangement: Arrangement::new(size),
            terminals: Vec::new(),
            home: home.to_path_buf(),
        }
    }

    /// The window without the terminals whose shell `is_running` denies. Their neighbours
    /// grow into the holes, as when a shell exits (`docs/design.md`, Windows and quitting).
    #[must_use]
    pub(crate) fn without_ended_shells(self, is_running: impl Fn(ShellId) -> bool) -> Restored {
        self.with_starts(|start| match start {
            TerminalStart::Running(shell) if !is_running(shell) => None,
            start @ (TerminalStart::Running(_) | TerminalStart::New { .. }) => Some(start),
        })
    }

    /// The window with a new shell in the folder of each terminal, for the shells of `host`, a
    /// shell host that is gone. Each terminal that showed one of its shells shows the text
    /// that `host` saved of it above the new shell.
    #[must_use]
    pub(crate) fn with_new_shells(self, host: Option<HostId>) -> Restored {
        self.with_starts(|start| {
            Some(match start {
                TerminalStart::Running(shell) => TerminalStart::New {
                    terminal_file: host.map(|host| file_name(host, shell)),
                },
                new @ TerminalStart::New { .. } => new,
            })
        })
    }

    /// The window with a terminal for each of `shells`, placed as a new terminal is, or at
    /// the end of the Shelf when the grid has no room.
    #[must_use]
    pub(crate) fn with_shells(self, shells: impl IntoIterator<Item = ShellId>) -> Restored {
        shells.into_iter().fold(self, |restored, shell| {
            let (arrangement, id) = match restored.arrangement.open(CellShape::SQUARE) {
                Ok(opened) => opened,
                Err(_) => restored.arrangement.open_minimized(),
            };
            let mut terminals = restored.terminals;
            terminals.push(RestoredTerminal {
                id,
                folder: restored.home.clone(),
                name: None,
                start: TerminalStart::Running(shell),
            });
            Restored {
                arrangement,
                terminals,
                ..restored
            }
        })
    }
}

impl<S> Restored<S> {
    /// The window with `start` applied to what each terminal starts with. A terminal that
    /// `start` gives `None` for is gone, and its neighbours grow into the hole, as when a
    /// shell exits.
    #[must_use]
    fn with_starts<T>(self, mut start: impl FnMut(S) -> Option<T>) -> Restored<T> {
        let started: Vec<(TerminalId, Option<RestoredTerminal<T>>)> = self
            .terminals
            .into_iter()
            .map(|terminal| {
                let RestoredTerminal {
                    id,
                    folder,
                    name,
                    start: before,
                } = terminal;
                let started = start(before).map(|start| RestoredTerminal {
                    id,
                    folder,
                    name,
                    start,
                });
                (id, started)
            })
            .collect();
        let arrangement = started
            .iter()
            .filter(|(_, started)| started.is_none())
            .fold(self.arrangement, |arrangement, (id, _)| {
                arrangement.close(*id).unwrap_or(arrangement)
            });
        Restored {
            arrangement,
            terminals: started
                .into_iter()
                .filter_map(|(_, started)| started)
                .collect(),
            home: self.home,
        }
    }
}

/// What a restored terminal starts with, before a launch looks it up (`ReadyStart`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TerminalStart {
    /// The shell of the shell host that the saved file records for it. `Saved::restore` gives
    /// only shells that run.
    Running(ShellId),
    /// A new shell in the terminal's folder.
    New {
        /// The name of the terminal file whose text shows above the new shell, after a logout
        /// or a reboot ended the shell that the terminal showed (`docs/design.md`, Windows and
        /// quitting).
        terminal_file: Option<String>,
    },
}

impl TerminalStart {
    /// A new shell in an empty terminal.
    const EMPTY: TerminalStart = TerminalStart::New {
        terminal_file: None,
    };
}

/// A terminal to start for a restored window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RestoredTerminal<S = TerminalStart> {
    /// The terminal in the arrangement.
    pub(crate) id: TerminalId,
    /// The folder its new shell starts in, and the folder of a running shell that reported
    /// none.
    pub(crate) folder: PathBuf,
    /// The title given by a rename.
    pub(crate) name: Option<String>,
    /// The shell it shows.
    pub(crate) start: S,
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
    /// The title given by a rename. The automatic title is not saved, because the state of a
    /// shell that runs brings back the title its program set, and a new shell has none.
    pub(crate) name: Option<String>,
    /// The number of the shell in the shell host that the terminal shows. Files from before
    /// it was saved, and Windows, have none, and the terminal starts a new shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) shell: Option<ShellId>,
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
    /// Whether the user answered "Not now" to Ruta's offer to turn on Claude Code's
    /// notifications, which hides the Notifications button for good (`docs/design.md`, Claude
    /// Code's notifications). The key keeps the name from the offer of Claude Code's bell, so
    /// that answer counts too, because it was to the same question about Claude Code. Files
    /// from before it was saved have none, which means no answer.
    #[serde(default, rename = "claude_bell_declined")]
    pub(crate) claude_notifications_declined: bool,
    /// The form that every diff opens in, from the last switch between side by side and
    /// unified (`docs/design.md`, Look). Files from before it was saved have none, which means
    /// unified.
    #[serde(default)]
    pub(crate) diff_form: DiffForm,
    /// The place that every preview opens in, from the last move between over the window and
    /// beside it (`docs/design.md`, Look). Files from before it was saved have none, which
    /// means over the window.
    #[serde(default)]
    pub(crate) preview_place: Place,
    /// The width of the sidebar in every window, in characters, which a drag of its edge
    /// sets. Files from before it was saved have none, which means the default width.
    #[serde(default)]
    pub(crate) sidebar_width: Option<u16>,
    /// The width of the preview beside the grid in every window, in characters, which a drag of
    /// its left edge sets. Files from before it was saved have none, which means the default
    /// width.
    #[serde(default)]
    pub(crate) panel_width: Option<u16>,
    /// The shell host that gave the terminals' shells their numbers. A file without shells has
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) shell_host: Option<HostId>,
    /// Whether a launch showed the welcome (`docs/design.md`, Welcome). Files from before it
    /// was saved have none, which `has_seen_welcome` reads with the windows.
    #[serde(default)]
    pub(crate) welcome_seen: bool,
}

/// A window that a launch opens: its arrangement, where it was and its sidebar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RestoredWindow<S = TerminalStart> {
    pub(crate) restored: Restored<S>,
    pub(crate) bounds: Option<WindowBounds>,
    pub(crate) sidebar: SidebarState,
}

impl Saved {
    /// The windows that a launch opens on a grid of `size`, when `running` are the shells of
    /// the shell host, or `None` without one. When the shell host is the one that numbered the
    /// saved shells, a terminal whose shell ended is gone, and a window with no terminal left
    /// doesn't open. Another shell host, such as a new one after a logout or a reboot, or none,
    /// knows none of the saved shells, so each terminal starts a new shell in its folder, below
    /// the text that the old shell host saved of its shell. A
    /// running shell that no terminal showed goes to the first window, or to a window of its
    /// own when none opens. No windows means a first launch.
    pub(crate) fn restore(
        &self,
        size: GridSize,
        home: &Path,
        is_folder: impl Fn(&Path) -> bool,
        running: Option<&RunningShells>,
    ) -> Vec<RestoredWindow> {
        let numbered_them = running.is_some_and(|running| Some(running.host) == self.shell_host);
        let running: Vec<ShellId> = running
            .map_or_default(|running| running.shells.iter().map(|listed| listed.shell).collect());
        let shown = if numbered_them {
            self.shells()
        } else {
            Vec::new()
        };
        let unshown: Vec<ShellId> = running
            .iter()
            .copied()
            .filter(|shell| !shown.contains(shell))
            .collect();
        let mut windows: Vec<RestoredWindow> = self
            .windows
            .iter()
            .map(|window| RestoredWindow {
                restored: if numbered_them {
                    window
                        .rebuild(size, home, &is_folder)
                        .without_ended_shells(|shell| running.contains(&shell))
                } else {
                    window
                        .rebuild(size, home, &is_folder)
                        .with_new_shells(self.shell_host)
                },
                bounds: window.bounds,
                sidebar: window.sidebar,
            })
            .filter(|window| !window.restored.arrangement.is_empty())
            .collect();
        if unshown.is_empty() {
            return windows;
        }
        match windows.first_mut() {
            Some(first) => {
                let restored = std::mem::replace(&mut first.restored, Restored::empty(size, home));
                first.restored = restored.with_shells(unshown);
            }
            None => windows.push(RestoredWindow {
                restored: Restored::empty(size, home).with_shells(unshown),
                bounds: None,
                sidebar: SidebarState::default(),
            }),
        }
        windows
    }

    /// The windows as a launch restores them once every shell has ended: each terminal
    /// starts a new shell in its folder.
    #[must_use]
    pub(crate) fn without_shells(self) -> Saved {
        let strip = |terminals: Vec<SavedTerminal>| -> Vec<SavedTerminal> {
            terminals
                .into_iter()
                .map(|terminal| SavedTerminal {
                    shell: None,
                    ..terminal
                })
                .collect()
        };
        let windows = self
            .windows
            .into_iter()
            .map(|window| SavedWindow {
                terminals: strip(window.terminals),
                minimized: strip(window.minimized),
                ..window
            })
            .collect();
        Saved {
            windows,
            shell_host: None,
            ..self
        }
    }

    /// Whether the user has seen the welcome. A file with saved windows counts as seen without
    /// the record, so a user who updates from a Ruta without the welcome doesn't get it.
    pub(crate) fn has_seen_welcome(&self) -> bool {
        self.welcome_seen || !self.windows.is_empty()
    }

    /// The shells of the shell host that the saved terminals show.
    pub(crate) fn shells(&self) -> Vec<ShellId> {
        self.windows
            .iter()
            .flat_map(|window| window.terminals.iter().chain(&window.minimized))
            .filter_map(|terminal| terminal.shell)
            .collect()
    }

    /// The names of the terminal files of the shells that the saved terminals show, which a
    /// launch keeps.
    pub(crate) fn terminal_files(&self) -> Vec<String> {
        self.shell_host.map_or_default(|host| {
            self.shells()
                .into_iter()
                .map(|shell| file_name(host, shell))
                .collect()
        })
    }

    /// The saved windows that have terminals, the font size change, the answer to the bell's
    /// offer, the form of a diff, the sidebar's width and the shell host in `text`, or `None`
    /// when `text` is not a state file.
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
