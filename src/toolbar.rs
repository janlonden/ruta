//! The layout of the toolbar from `docs/design.md`, sections "Toolbar", "Minimized terminals",
//! "Updates" and "Claude Code's notifications": which items show and how wide each one is,
//! from the widths the items want and the room the window gives, and what a press on the
//! toolbar does to the window. This module is in the pure core.

use crate::command::Platform;
use crate::status::{Ending, Mark, MinimizedTerminal};

/// The widths the toolbar's items take when they have all the room they want, in logical
/// pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wanted {
    /// The focused terminal's folder, or `None` when there is none.
    pub(crate) folder: Option<f32>,
    /// The branch, or `None` when the folder is outside a repo.
    pub(crate) branch: Option<f32>,
    /// The "Commands" label without its key.
    pub(crate) commands: f32,
    /// What the palette's key adds to the "Commands" label, with the space before it. It is
    /// zero when the palette has no key.
    pub(crate) commands_key: f32,
    /// Each entry of the minimized bar, in the bar's order.
    pub(crate) entries: Vec<f32>,
    /// The "+N" entry with the most digits it can have.
    pub(crate) more: f32,
    /// The update pill, or `None` while there is no Update.
    pub(crate) update: Option<PillWidths>,
    /// The notifications pill, or `None` while Ruta doesn't offer to turn on Claude Code's
    /// notifications.
    pub(crate) claude_notifications: Option<PillWidths>,
}

/// The widths of a pill's box at the right end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PillWidths {
    /// The pill with its label, such as "Update 0.4.0".
    pub(crate) label: f32,
    /// The pill with its icon alone.
    pub(crate) icon: f32,
}

/// The sizes of the toolbar that don't come from its text, in logical pixels at the current
/// font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sizes {
    /// The width right of the sidebar, or right of its labels where they pass its edge.
    pub(crate) room: f32,
    /// The width over the sidebar between its labels and its right edge, left of `room`, or
    /// `None` while the sidebar hides. The middle takes it once the folder and the branch are
    /// at their floors, before an item hides.
    pub(crate) over_sidebar: Option<f32>,
    /// The width of the window buttons at the right end, which Ruta draws on Windows. It is
    /// zero on the other platforms.
    pub(crate) window_buttons: f32,
    /// The width a folder that shows keeps at least.
    pub(crate) folder_floor: f32,
    /// The width a branch that shows keeps at least.
    pub(crate) branch_floor: f32,
    /// The space between two items of the middle and between two entries of the bar.
    pub(crate) gap: f32,
    /// The space at the two ends of the middle together.
    pub(crate) middle_padding: f32,
    /// The space at the two ends of the minimized bar together, which the bar has only while
    /// it shows an entry.
    pub(crate) bar_padding: f32,
    /// The space between two pills.
    pub(crate) pill_gap: f32,
    /// The space before the first pill.
    pub(crate) pills_start: f32,
    /// The space after the last pill, which the toolbar has only while a pill shows.
    pub(crate) pills_end: f32,
    /// The space after the middle or the minimized bar, which the toolbar has only while no
    /// pill shows.
    pub(crate) text_end: f32,
    /// The widest the minimized bar gets, as a part of `room` less the window buttons.
    pub(crate) bar_max_width: f32,
}

/// How the "Commands" label shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Commands {
    /// The label and the palette's key.
    WithKey,
    /// The label alone.
    WithoutKey,
    /// Nothing.
    Hidden,
}

/// How a pill at the right end shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pill {
    /// The pill with its label.
    Label,
    /// The pill with its icon alone, and the label in a tooltip.
    Icon,
}

/// What the toolbar shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The width of the folder, or `None` when it hides.
    pub(crate) folder: Option<f32>,
    /// The width of the branch, or `None` when it hides.
    pub(crate) branch: Option<f32>,
    /// How the "Commands" label shows.
    pub(crate) commands: Commands,
    /// How many minimized entries show from the start. A "+N" entry counts the rest.
    pub(crate) shown_entries: usize,
    /// How the update pill shows, or `None` while there is no Update.
    pub(crate) update: Option<Pill>,
    /// How the notifications pill shows, or `None` while Ruta doesn't offer it.
    pub(crate) claude_notifications: Option<Pill>,
    /// How far the middle reaches left over the sidebar, up to `Sizes::over_sidebar`, or
    /// `None` while it keeps right of the sidebar and centers its items there. A middle that
    /// reaches starts its items at its left end, so once it reaches all the way, the folder
    /// starts one gap after the sidebar's labels (`docs/design.md`, Toolbar).
    pub(crate) over_sidebar: Option<f32>,
}

impl Fit {
    /// Whether a pill shows, which gives the toolbar the space after the last pill.
    pub(crate) fn shows_pill(&self) -> bool {
        self.update.is_some() || self.claude_notifications.is_some()
    }
}

/// How the two pills at the right end show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pills {
    update: Pill,
    /// `None` when the notifications pill hides.
    claude_notifications: Option<Pill>,
}

impl Pills {
    /// The pills in the order they give up their room: the notifications pill drops its label,
    /// the notifications pill hides, and then the update pill drops its label.
    const DROPPING: [Pills; 4] = [
        Pills {
            update: Pill::Label,
            claude_notifications: Some(Pill::Label),
        },
        Pills {
            update: Pill::Label,
            claude_notifications: Some(Pill::Icon),
        },
        Pills {
            update: Pill::Label,
            claude_notifications: None,
        },
        Pills::FEWEST,
    ];

    /// The last step of `DROPPING`, which the toolbar keeps however narrow it gets.
    const FEWEST: Pills = Pills {
        update: Pill::Icon,
        claude_notifications: None,
    };

    /// The width that the pills of `wanted` take, with the space before, between and after
    /// them, or the space at the toolbar's end when none shows.
    fn width(self, wanted: &Wanted, sizes: &Sizes) -> f32 {
        let width = |widths: Option<PillWidths>, pill: Option<Pill>| {
            widths.zip(pill).map(|(widths, pill)| match pill {
                Pill::Label => widths.label,
                Pill::Icon => widths.icon,
            })
        };
        let shown = [
            width(wanted.update, Some(self.update)),
            width(wanted.claude_notifications, self.claude_notifications),
        ];
        if shown.iter().all(Option::is_none) {
            return sizes.text_end;
        }
        sizes.pills_start + row_width(shown.into_iter().flatten(), sizes.pill_gap) + sizes.pills_end
    }

    /// The toolbar's `fit` with these pills, for the pills that `wanted` has.
    fn shown(self, wanted: &Wanted, fit: Fit) -> Fit {
        Fit {
            update: wanted.update.map(|_| self.update),
            claude_notifications: wanted.claude_notifications.and(self.claude_notifications),
            ..fit
        }
    }
}

impl Sizes {
    /// The width the middle and the minimized bar share: `room` less the window buttons.
    fn items_room(&self) -> f32 {
        self.room - self.window_buttons
    }

    /// The most room the middle takes over the sidebar.
    fn reach(&self) -> f32 {
        self.over_sidebar.unwrap_or(0.)
    }

    /// Whether the middle at `floor_width` fits beside a minimized bar of `bar_width`, with
    /// the room over the sidebar.
    fn middle_fits(&self, floor_width: f32, bar_width: f32) -> bool {
        floor_width <= self.items_room() - bar_width + self.reach()
    }
}

/// The toolbar's items that fit in `sizes.room` beside the window buttons. The pills take
/// their widths first. They give up their room in the order of `Pills::DROPPING` only when
/// nothing but the "+N" entry would be left beside them.
#[must_use]
pub(crate) fn fit(wanted: &Wanted, sizes: &Sizes) -> Fit {
    let beside = |pills: Pills| Sizes {
        room: sizes.room - pills.width(wanted, sizes),
        ..*sizes
    };
    let [labels, dropping @ ..] = Pills::DROPPING;
    let room = beside(labels);
    if fits_beside_more_entry(wanted, &room) {
        return labels.shown(wanted, fit_items(wanted, &room));
    }
    // The room an icon gives back would bring back items that hid before its label.
    let pills = dropping
        .into_iter()
        .find(|&pills| fits_beside_more_entry(wanted, &beside(pills)))
        .unwrap_or(Pills::FEWEST);
    pills.shown(
        wanted,
        place(wanted, &beside(pills), Middle::NOTHING, 0, Reach::All),
    )
}

/// Whether the empty middle and the "+N" entry fit in `sizes.room` and the room over the
/// sidebar.
fn fits_beside_more_entry(wanted: &Wanted, sizes: &Sizes) -> bool {
    sizes.middle_fits(
        Middle::NOTHING.floor_width(wanted, sizes),
        bar_width(wanted, sizes, 0),
    )
}

/// The items of the middle and the minimized bar that fit in `sizes.room`, beside the window
/// buttons and the pills.
fn fit_items(wanted: &Wanted, sizes: &Sizes) -> Fit {
    let capped = entries_within(wanted, sizes, sizes.items_room() * sizes.bar_max_width);
    let fits = |middle: Middle, entries: usize| {
        sizes.middle_fits(
            middle.floor_width(wanted, sizes),
            bar_width(wanted, sizes, entries),
        )
    };
    if let Some(entries) = (0..=capped)
        .rev()
        .find(|&entries| fits(Middle::ALL, entries))
    {
        // The middle reaches over the sidebar before the bar leaves out an entry below its
        // cap (`docs/design.md`, Toolbar).
        let reach = if entries == capped {
            Reach::AsNeeded
        } else {
            Reach::All
        };
        return place(wanted, sizes, Middle::ALL, entries, reach);
    }
    let middle = Middle::HIDING
        .into_iter()
        .find(|&middle| fits(middle, 0))
        .unwrap_or(Middle::NOTHING);
    place(wanted, sizes, middle, 0, Reach::All)
}

/// How far the middle reaches over the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// As far as the middle needs once the branch and the folder are at their floors.
    AsNeeded,
    /// All the way to the sidebar's labels, once the bar leaves out an entry below its cap or
    /// the middle hides an item.
    All,
}

/// The items of the middle that the toolbar may show.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Middle {
    folder: bool,
    branch: bool,
    commands: Commands,
}

impl Middle {
    /// Every item of the middle.
    const ALL: Middle = Middle {
        folder: true,
        branch: true,
        commands: Commands::WithKey,
    };

    /// The middle with fewer and fewer items, in the order the toolbar hides them once the
    /// minimized bar has only its "+N" entry left.
    const HIDING: [Middle; 4] = [
        Middle {
            folder: true,
            branch: false,
            commands: Commands::WithKey,
        },
        Middle {
            folder: false,
            branch: false,
            commands: Commands::WithKey,
        },
        Middle {
            folder: false,
            branch: false,
            commands: Commands::WithoutKey,
        },
        Middle::NOTHING,
    ];

    /// The middle with no items, the last step of `HIDING`.
    const NOTHING: Middle = Middle {
        folder: false,
        branch: false,
        commands: Commands::Hidden,
    };

    /// The widths of the folder, the branch and the "Commands" label that show, with all
    /// the room they want.
    fn wanted(self, wanted: &Wanted) -> [Option<f32>; 3] {
        let commands = match self.commands {
            Commands::WithKey => Some(wanted.commands + wanted.commands_key),
            Commands::WithoutKey => Some(wanted.commands),
            Commands::Hidden => None,
        };
        [
            wanted.folder.filter(|_| self.folder),
            wanted.branch.filter(|_| self.branch),
            commands,
        ]
    }

    /// The width of the middle with the folder and the branch at their floors.
    fn floor_width(self, wanted: &Wanted, sizes: &Sizes) -> f32 {
        let [folder, branch, commands] = self.wanted(wanted);
        let items = [
            folder.map(|folder| folder.min(sizes.folder_floor)),
            branch.map(|branch| branch.min(sizes.branch_floor)),
            commands,
        ];
        middle_width(items, sizes)
    }
}

/// The width of the middle with the items that show.
fn middle_width(items: [Option<f32>; 3], sizes: &Sizes) -> f32 {
    sizes.middle_padding + row_width(items.into_iter().flatten(), sizes.gap)
}

/// The toolbar with the items of `middle` and `entries` minimized entries. The branch and
/// then the folder give up what the middle needs beyond the room the bar leaves it, each down
/// to its floor. With `Reach::AsNeeded` the middle then takes the rest from over the sidebar,
/// and with `Reach::All` that room counts as the middle's from the start.
fn place(wanted: &Wanted, sizes: &Sizes, middle: Middle, entries: usize, reach: Reach) -> Fit {
    let items = middle.wanted(wanted);
    let [folder, branch, _] = items;
    let width = middle_width(items, sizes);
    let reached = match reach {
        Reach::AsNeeded => 0.,
        Reach::All => sizes.reach(),
    };
    let room = sizes.items_room() - bar_width(wanted, sizes, entries) + reached;
    let excess = (width - room).max(0.);
    let branch_cut = branch.map_or(0., |branch| {
        excess.min(branch - branch.min(sizes.branch_floor))
    });
    let folder_cut = folder.map_or(0., |folder| {
        (excess - branch_cut).min(folder - folder.min(sizes.folder_floor))
    });
    Fit {
        folder: folder.map(|folder| folder - folder_cut),
        branch: branch.map(|branch| branch - branch_cut),
        commands: middle.commands,
        shown_entries: entries,
        update: None,
        claude_notifications: None,
        over_sidebar: match reach {
            Reach::AsNeeded => {
                let needed = excess - branch_cut - folder_cut;
                sizes
                    .over_sidebar
                    .filter(|_| needed > 0.)
                    .map(|most| needed.min(most))
            }
            Reach::All => sizes.over_sidebar,
        },
    }
}

/// The most entries that show from the start with the minimized bar no wider than `limit`,
/// or none, which leaves the "+N" entry alone.
fn entries_within(wanted: &Wanted, sizes: &Sizes, limit: f32) -> usize {
    (0..=wanted.entries.len())
        .rev()
        .find(|&shown| bar_width(wanted, sizes, shown) <= limit)
        .unwrap_or(0)
}

/// The width of the minimized bar with `shown` entries from the start, and the "+N" entry
/// when that leaves some out. Without a minimized terminal the bar takes nothing, so the
/// middle's neighbour is the first pill or the toolbar's end.
fn bar_width(wanted: &Wanted, sizes: &Sizes, shown: usize) -> f32 {
    if wanted.entries.is_empty() {
        return 0.;
    }
    let more = (shown < wanted.entries.len()).then_some(wanted.more);
    let items = wanted.entries[..shown].iter().copied().chain(more);
    sizes.bar_padding + row_width(items, sizes.gap)
}

/// The width of items in a row with `gap` between each two.
fn row_width(items: impl Iterator<Item = f32>, gap: f32) -> f32 {
    let (count, sum) = items.fold((0_usize, 0.), |(count, sum), width| {
        (count + 1, sum + width)
    });
    sum + gap * count.saturating_sub(1) as f32
}

/// The "+N" entry at the end of the minimized bar: how many minimized terminals the bar
/// leaves out, and the most urgent of their marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct More {
    /// How many minimized terminals the bar leaves out.
    pub(crate) count: usize,
    /// The most urgent mark among them.
    pub(crate) mark: Mark,
}

/// The text of the "+N" entry for `count` minimized terminals.
pub(crate) fn more_label(count: usize) -> String {
    format!("+{count}")
}

/// The "+N" entry for the minimized terminals the bar leaves out, or `None` when it shows
/// them all.
#[must_use]
pub(crate) fn more(hidden: &[MinimizedTerminal]) -> Option<More> {
    let mark = hidden
        .iter()
        .map(|terminal| terminal.mark)
        .max_by_key(|&mark| urgency(mark))?;
    Some(More {
        count: hidden.len(),
        mark,
    })
}

/// How much a mark asks for the user, which picks the mark of the "+N" entry.
fn urgency(mark: Mark) -> u8 {
    match mark {
        Mark::Idle => 0,
        Mark::Running => 1,
        Mark::Ended(Ending::Finished) => 2,
        Mark::Ended(Ending::Failed) => 3,
        Mark::Attention => 4,
    }
}

/// What a press of the left button on the toolbar does to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarPress {
    /// The window follows the pointer until the button goes up.
    MoveWindow,
    /// The system does what a double click on a title bar does. On Windows the system does
    /// it by itself, because the toolbar is the window's drag area.
    TitleBarDoubleClick,
    /// The window maximizes, or restores when it is maximized.
    ZoomWindow,
}

/// What the press with `click_count` of a run of clicks on the toolbar does on `platform`
/// (`docs/design.md`, Toolbar). GPUI does nothing for a title bar's double click on Linux, so
/// the window maximizes or restores itself there, as Windows does.
pub(crate) fn press(platform: Platform, click_count: usize) -> ToolbarPress {
    if click_count != 2 {
        return ToolbarPress::MoveWindow;
    }
    match platform {
        Platform::MacOs | Platform::Windows => ToolbarPress::TitleBarDoubleClick,
        Platform::Linux => ToolbarPress::ZoomWindow,
    }
}

#[cfg(test)]
mod tests;
