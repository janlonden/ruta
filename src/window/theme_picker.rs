//! "Choose theme" in a window, from `docs/design.md`, section "Choose theme". This module is in
//! the shell. The picker is a box over the grid in the palette's place, so a window key closes
//! it first and Esc gives the keyboard back to where it was.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow};
use crate::theme_picker_view::{self, ThemePickerEvent, ThemePickerView};
use crate::themes::Appearance;

impl RutaWindow {
    /// "Choose theme", while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn theme_picker(&self) -> Option<&gpui::Entity<ThemePickerView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::ThemePicker(subscribed) => Some(&subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::Settings(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// Opens "Choose theme" over the grid on the list of `appearance`. Enter writes the themes
    /// it keeps, and the box closing shows the config file's theme again.
    pub(super) fn open_theme_picker(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let returns_to = self.keyboard(window, cx);
        let view = cx.new(|cx| ThemePickerView::new(appearance, window, cx));
        let picker = Self::open_subscribed_view(
            view,
            window,
            cx,
            |this, event: &ThemePickerEvent, window, cx| {
                if let ThemePickerEvent::Keep {
                    kept,
                    window_appearance,
                } = event
                {
                    theme_picker_view::keep(kept, *window_appearance, cx);
                }
                this.close_box(window, cx);
            },
        );
        self.open_box(OpenBox::ThemePicker(picker), returns_to, cx);
    }
}
