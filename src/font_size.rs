//! The font size: the `font.size` setting plus a change that the font size commands make. This
//! module is in the pure core. `docs/design.md`, section "Look", holds the rules.

/// The smallest font size, in pixels.
pub(crate) const MIN: f32 = 6.;
/// The largest font size, in pixels.
pub(crate) const MAX: f32 = 72.;

/// The font size when the config file sets none, in pixels. The layout has the pixel sizes
/// that the design lists at this size.
pub(crate) const DEFAULT: f32 = 12.;

/// The toolbar never gets below this height, because the macOS window buttons need it.
pub(crate) const TOOLBAR_MINIMUM: f32 = 40.;

/// The font size that `setting` and `change` give, kept from `MIN` to `MAX`.
#[must_use]
pub(crate) fn size(setting: f32, change: i32) -> f32 {
    (setting + change as f32).clamp(MIN, MAX)
}

/// The change after "Increase font size". It starts from the size that shows, and stays
/// as it was when the new size would pass `MAX`.
#[must_use]
pub(crate) fn increase(setting: f32, change: i32) -> i32 {
    moved(setting, change, 1.)
}

/// The change after "Decrease font size". It starts from the size that shows, and stays
/// as it was when the new size would pass `MIN`.
#[must_use]
pub(crate) fn decrease(setting: f32, change: i32) -> i32 {
    moved(setting, change, -1.)
}

fn moved(setting: f32, change: i32, step: f32) -> i32 {
    let target = size(setting, change) + step;
    if (MIN..=MAX).contains(&target) {
        (target - setting).round() as i32
    } else {
        change
    }
}

/// How much larger than the layout of the design the layout is at `font_size`.
pub(crate) fn scale(font_size: f32) -> f32 {
    font_size / DEFAULT
}

/// The height of the toolbar at `font_size`.
pub(crate) fn toolbar_height(font_size: f32) -> f32 {
    (TOOLBAR_MINIMUM * scale(font_size)).max(TOOLBAR_MINIMUM)
}

/// How far below their place at the default font size the macOS window buttons sit at
/// `font_size`: half of what the toolbar grew, so their middle stays on the toolbar's middle
/// (`docs/design.md`, Look).
pub(crate) fn window_buttons_shift(font_size: f32) -> f32 {
    (toolbar_height(font_size) - TOOLBAR_MINIMUM) / 2.
}

#[cfg(test)]
mod tests;
