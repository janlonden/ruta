//! "Choose theme" in a window, from `docs/design.md`, section "Choose theme". This module is in
//! the shell. The picker is a box over the grid, so a window key closes it first and Esc gives
//! the keyboard back to where it was. It lies at the place of a list. From a row of the scope
//! Settings it takes the palette's place, and Esc and Enter give the palette back.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow, SubscribedView};
use crate::over_grid::Transition;
use crate::theme_picker_view::{self, Place, ThemePickerEvent, ThemePickerView};
use crate::themes::Appearance;

impl RutaWindow {
    /// "Choose theme", while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn theme_picker(&self) -> Option<&gpui::Entity<ThemePickerView>> {
        let OpenBox::ThemePicker(subscribed) = self.over_grid.open_box()? else {
            return None;
        };
        Some(&subscribed.view)
    }

    /// Opens "Choose theme" over the grid on the list of `appearance`, at the place of a list.
    pub(super) fn open_theme_picker(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            OpenBox::ThemePicker(Self::theme_picker_at(
                appearance,
                Place::Palette,
                window,
                cx,
            ))
        });
    }

    /// Shows "Choose theme" on the list of `appearance` in the place of the open palette,
    /// which comes back when the picker closes by Esc or Enter.
    pub(super) fn open_theme_picker_in_place(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_box(Transition::OpenBoxInPlace, window, cx, |window, cx| {
            OpenBox::ThemePicker(Self::theme_picker_at(
                appearance,
                Place::Settings,
                window,
                cx,
            ))
        });
    }

    /// "Choose theme" on the list of `appearance` at `place`. Enter writes the themes it keeps,
    /// and the picker closing shows the config file's theme again.
    fn theme_picker_at(
        appearance: Appearance,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SubscribedView<ThemePickerView> {
        let view = cx.new(|cx| ThemePickerView::new(appearance, place, window, cx));
        Self::open_subscribed_view(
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
        )
    }
}
