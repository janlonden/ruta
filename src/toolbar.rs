//! The layout of the Toolbar from `docs/design.md`, sections "Toolbar", "Updates" and "Claude
//! Code's notifications": where the Palette field lies, how wide it is and what it shows, and
//! how the Update button shows, from the widths the parts want and where the grid and the
//! buttons lie, and what a press on the Toolbar does to the window. This module is in the pure
//! core.

use crate::command::Platform;

/// The widths the Toolbar's parts take when they have all the room they want, in logical
/// pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wanted {
    /// The focused terminal's folder, or `None` when there is none.
    pub(crate) folder: Option<f32>,
    /// The branch, or `None` when the folder is outside a repo.
    pub(crate) branch: Option<f32>,
    /// The palette's key as key caps, or `None` when the palette has no key.
    pub(crate) key: Option<f32>,
    /// The Update button, or `None` while there is no Update.
    pub(crate) update: Option<ButtonWidths>,
    /// The Notifications button, which shows only its icon, or `None` while Ruta doesn't offer
    /// to turn on Claude Code's notifications.
    pub(crate) notifications: Option<f32>,
}

/// The widths of a button at the right end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ButtonWidths {
    /// The button with its label, such as "Update 0.4.0".
    pub(crate) label: f32,
    /// The button with its icon alone.
    pub(crate) icon: f32,
}

/// Where the Toolbar's neighbours of the field lie and the sizes that don't come from text, in
/// logical pixels from the window's left edge at the current font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sizes {
    /// The middle of the grid, where the field's middle lies.
    pub(crate) grid_middle: f32,
    /// Where the sidebar button's box ends, or the key caps beside it while the keys bar shows.
    pub(crate) sidebar_button_end: f32,
    /// Where the buttons at the right end end, or the field at the latest without them.
    pub(crate) buttons_end: f32,
    /// The widest the field gets.
    pub(crate) field_width: f32,
    /// The least space between the field and a neighbour, and the space between two buttons.
    pub(crate) spacing: f32,
    /// The width a folder that shows keeps at least, until the Update button shows its icon.
    pub(crate) folder_floor: f32,
    /// The width a branch that shows keeps at least.
    pub(crate) branch_floor: f32,
    /// The width of the icon before the folder and before the branch.
    pub(crate) icon: f32,
    /// The space between two parts in the field.
    pub(crate) gap: f32,
    /// The least space between the field's ends and its text.
    pub(crate) padding: f32,
    /// The space between the key caps and the field's right end.
    pub(crate) key_inset: f32,
}

/// How a button at the right end shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonForm {
    /// The button with its label.
    Label,
    /// The button with its icon alone, and the label in a tooltip.
    Icon,
}

/// Where the Palette field lies and what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Field {
    /// Where the field starts from the window's left edge.
    pub(crate) left: f32,
    pub(crate) width: f32,
    /// The width of the folder, or `None` when it hides.
    pub(crate) folder: Option<f32>,
    /// The width of the branch, or `None` when it hides.
    pub(crate) branch: Option<f32>,
    /// Whether the palette's key shows at the field's right end.
    pub(crate) key: bool,
}

/// What the Toolbar shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The field, or `None` when it has no room.
    pub(crate) field: Option<Field>,
    /// How the Update button shows, or `None` while there is no Update or no room for it.
    pub(crate) update: Option<ButtonForm>,
    /// Whether the Notifications button shows.
    pub(crate) notifications: bool,
}

/// The parts of the field that may show besides the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Parts {
    key: bool,
    branch: bool,
}

impl Parts {
    /// The parts in the order the field gives them up: the key, and then the branch.
    const GIVING_UP: [Parts; 3] = [
        Parts {
            key: true,
            branch: true,
        },
        Parts {
            key: false,
            branch: true,
        },
        Parts::FOLDER,
    ];

    /// The folder alone.
    const FOLDER: Parts = Parts {
        key: false,
        branch: false,
    };
}

impl Sizes {
    /// The space at each end of the field outside its text: the key caps with their inset and
    /// a gap while the key shows, and the padding otherwise. The text sits in the field's
    /// middle, so both ends take it.
    fn side(&self, key: Option<f32>) -> f32 {
        key.map_or(self.padding, |key| self.key_inset + key + self.gap)
    }

    /// Whether buttons that take `buttons` at the right end keep the spacing from the sidebar
    /// button.
    fn has_room_for(&self, buttons: f32) -> bool {
        self.buttons_end - buttons >= self.sidebar_button_end + self.spacing
    }

    /// The widest the field gets while the buttons at the right end take `buttons`: as wide
    /// as twice the room from the grid's middle to the nearer neighbour, less the spacing.
    fn field_room(&self, buttons: f32) -> f32 {
        let right = if buttons > 0. {
            self.buttons_end - buttons - self.spacing
        } else {
            self.buttons_end
        };
        let left = self.sidebar_button_end + self.spacing;
        let half = (self.grid_middle - left).min(right - self.grid_middle);
        (2. * half).clamp(0., self.field_width)
    }
}

/// Where a box lies across the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Across {
    /// Where the box starts from the window's left edge.
    pub(crate) left: f32,
    pub(crate) width: f32,
}

/// The room across a window for the Command palette's box, in logical pixels from the window's
/// left edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaletteRoom {
    /// The middle of the grid, where the box's middle lies.
    pub(crate) grid_middle: f32,
    /// Where the window buttons end on macOS, and the window's left edge elsewhere. The system
    /// draws its window buttons over the box, and a click there would close the window.
    pub(crate) left_end: f32,
    /// The window's right edge.
    pub(crate) right_end: f32,
    /// The least space between the box and `left_end` or `right_end`.
    pub(crate) spacing: f32,
}

impl PaletteRoom {
    /// Where the box lies: `width` wide with its middle on the grid's middle, and narrower
    /// where that would bring it within the spacing of either end (`docs/design.md`, Command
    /// palette).
    #[must_use]
    pub(crate) fn palette_box(&self, width: f32) -> Across {
        let room = (self.grid_middle - self.left_end - self.spacing)
            .min(self.right_end - self.spacing - self.grid_middle)
            .max(0.);
        let width = width.min(2. * room);
        Across {
            left: self.grid_middle - width / 2.,
            width,
        }
    }
}

/// What the Toolbar shows of `wanted`. The field keeps its middle on the grid's middle and
/// narrows from both ends before it comes within the spacing of a neighbour. As it narrows,
/// the branch and then the folder shorten to their floors, and then it gives up the key and
/// the branch. Once the folder at its floor doesn't fit, the Update button shows its icon, and
/// the field shows the folder alone, as short as it must be, or hides without it. When the
/// buttons at the right end come within the spacing of the sidebar button, the Notifications
/// button hides, and then the Update button (`docs/design.md`, Toolbar).
#[must_use]
pub(crate) fn fit(wanted: &Wanted, sizes: &Sizes) -> Fit {
    let (label, icon) = match wanted.update {
        Some(_) => (Some(ButtonForm::Label), Some(ButtonForm::Icon)),
        None => (None, None),
    };
    let notifications = wanted.notifications.is_some();
    let width = |form: Option<ButtonForm>| {
        sizes.field_room(buttons_width(wanted, sizes, form, notifications))
    };
    if let Some(field) = fitting_field(wanted, sizes, width(label)) {
        return Fit {
            field: Some(field),
            update: label,
            notifications,
        };
    }
    if sizes.has_room_for(buttons_width(wanted, sizes, icon, notifications)) {
        // The room an icon gives back would bring back parts that hid before its label.
        let field = place(wanted, sizes, width(icon), Parts::FOLDER, Floors::Not);
        return Fit {
            field: Some(field).filter(|field| field.folder.is_some()),
            update: icon,
            notifications,
        };
    }
    let update = icon.filter(|_| sizes.has_room_for(buttons_width(wanted, sizes, icon, false)));
    Fit {
        field: None,
        update,
        notifications: false,
    }
}

/// The field `width` wide with the most parts whose text fits at its floors, or `None` when
/// not even the folder at its floor fits.
fn fitting_field(wanted: &Wanted, sizes: &Sizes, width: f32) -> Option<Field> {
    Parts::GIVING_UP
        .into_iter()
        .find(|&parts| {
            let key = wanted.key.filter(|_| parts.key);
            let floors = text_width(
                [
                    wanted.folder.map(|folder| folder.min(sizes.folder_floor)),
                    wanted
                        .branch
                        .filter(|_| parts.branch)
                        .map(|branch| branch.min(sizes.branch_floor)),
                ],
                sizes,
            );
            floors + 2. * sizes.side(key) <= width
        })
        .map(|parts| place(wanted, sizes, width, parts, Floors::Kept))
}

/// Whether a text shortens only down to its floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Floors {
    Kept,
    Not,
}

/// The field `width` wide with `parts`. The branch and then the folder give up what the text
/// needs beyond the room, down to their floors while `floors` keeps them.
fn place(wanted: &Wanted, sizes: &Sizes, width: f32, parts: Parts, floors: Floors) -> Field {
    let key = wanted.key.filter(|_| parts.key);
    let branch = wanted.branch.filter(|_| parts.branch);
    let room = width - 2. * sizes.side(key);
    let excess = (text_width([wanted.folder, branch], sizes) - room).max(0.);
    let floor = |text: f32, floor: f32| match floors {
        Floors::Kept => text.min(floor),
        Floors::Not => 0.,
    };
    let branch_cut = branch.map_or(0., |branch| {
        excess.min(branch - floor(branch, sizes.branch_floor))
    });
    let folder_cut = wanted.folder.map_or(0., |folder| {
        (excess - branch_cut).min(folder - floor(folder, sizes.folder_floor))
    });
    Field {
        left: sizes.grid_middle - width / 2.,
        width,
        folder: wanted
            .folder
            .map(|folder| folder - folder_cut)
            .filter(|&folder| folder > 0.),
        branch: branch.map(|branch| branch - branch_cut),
        key: key.is_some(),
    }
}

/// The width of the field's text: an icon and a gap before each of `texts` that shows, and a
/// gap between them.
fn text_width(texts: [Option<f32>; 2], sizes: &Sizes) -> f32 {
    row_width(
        texts
            .into_iter()
            .flatten()
            .map(|text| sizes.icon + sizes.gap + text),
        sizes.gap,
    )
}

/// The width that the buttons at the right end take with the Update button in `form` and the
/// Notifications button while `notifications` shows it, with the spacing between them.
fn buttons_width(
    wanted: &Wanted,
    sizes: &Sizes,
    form: Option<ButtonForm>,
    notifications: bool,
) -> f32 {
    let update = wanted.update.zip(form).map(|(widths, form)| match form {
        ButtonForm::Label => widths.label,
        ButtonForm::Icon => widths.icon,
    });
    row_width(
        [wanted.notifications.filter(|_| notifications), update]
            .into_iter()
            .flatten(),
        sizes.spacing,
    )
}

/// The width of items in a row with `gap` between each two.
fn row_width(items: impl Iterator<Item = f32>, gap: f32) -> f32 {
    let (count, sum) = items.fold((0_usize, 0.), |(count, sum), width| {
        (count + 1, sum + width)
    });
    sum + gap * count.saturating_sub(1) as f32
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
