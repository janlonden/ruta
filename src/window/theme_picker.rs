//! "Choose theme" in a window, from `docs/design.md`, section "Choose theme". This module is in
//! the shell. The picker is a box over the grid, so a window key closes it first and Esc gives
//! the keyboard back to where it was. From the palette it lies in the palette's place. From the
//! settings sheet it takes the sheet's place, and Esc and Enter give the sheet back.

use gpui::{AppContext, Context, Entity, Focusable, Window};

use super::{BoxOverGrid, OpenBox, RutaWindow, SubscribedView};
use crate::settings_view::SettingsView;
use crate::theme_picker_view::{self, Place, ThemePickerEvent, ThemePickerView};
use crate::themes::Appearance;

/// "Choose theme" while it is open, and the settings sheet that it took the place of.
pub(super) struct OpenThemePicker {
    pub(super) subscribed: SubscribedView<ThemePickerView>,
    /// The sheet, which comes back when the picker closes by Esc or Enter.
    sheet: Option<SubscribedView<SettingsView>>,
}

impl OpenThemePicker {
    /// Whether the picker took the settings sheet's place.
    pub(super) fn is_in_sheet(&self) -> bool {
        self.sheet.is_some()
    }
}

impl RutaWindow {
    /// "Choose theme", while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn theme_picker(&self) -> Option<&Entity<ThemePickerView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::ThemePicker(open) => Some(&open.subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::Settings(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// "Choose theme" while it is open in the settings sheet's place.
    pub(super) fn theme_picker_in_sheet(&self) -> Option<&Entity<ThemePickerView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::ThemePicker(open) => open.is_in_sheet().then_some(&open.subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::Settings(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// Opens "Choose theme" over the grid on the list of `appearance`, in the palette's place.
    pub(super) fn open_theme_picker(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let returns_to = self.keyboard(window, cx);
        let open = Self::theme_picker_over(appearance, None, window, cx);
        self.open_box(OpenBox::ThemePicker(open), returns_to, cx);
    }

    /// Shows "Choose theme" on the list of `appearance` in the place of the open settings
    /// sheet, which comes back when the picker closes by Esc or Enter.
    pub(super) fn open_theme_picker_in_sheet(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.over_grid.take() {
            Some(BoxOverGrid {
                open: OpenBox::Settings(sheet),
                returns_to,
            }) => {
                let open = Self::theme_picker_over(appearance, Some(sheet), window, cx);
                self.open_box(OpenBox::ThemePicker(open), returns_to, cx);
            }
            other => {
                self.over_grid = other;
                self.open_theme_picker(appearance, window, cx);
            }
        }
    }

    /// "Choose theme" on the list of `appearance`, in the place of `sheet` when there is one.
    /// Enter writes the themes it keeps, and the picker closing shows the config file's theme
    /// again.
    fn theme_picker_over(
        appearance: Appearance,
        sheet: Option<SubscribedView<SettingsView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> OpenThemePicker {
        let place = if sheet.is_some() {
            Place::Sheet
        } else {
            Place::Palette
        };
        let view = cx.new(|cx| ThemePickerView::new(appearance, place, window, cx));
        let subscribed = Self::open_subscribed_view(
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
                this.close_theme_picker(window, cx);
            },
        );
        OpenThemePicker { subscribed, sheet }
    }

    /// Closes "Choose theme", and gives the keyboard to the settings sheet whose place it
    /// took, or back to where it was when the picker opened.
    fn close_theme_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = match self.over_grid.as_mut().map(|over_grid| &mut over_grid.open) {
            Some(OpenBox::ThemePicker(open)) => open.sheet.take(),
            Some(
                OpenBox::Palette(_)
                | OpenBox::FileSearch(_)
                | OpenBox::SearchInFiles(_)
                | OpenBox::Menu(_)
                | OpenBox::Rename(_)
                | OpenBox::Settings(_)
                | OpenBox::Welcome(_),
            )
            | None => None,
        };
        let Some(sheet) = sheet else {
            return self.close_box(window, cx);
        };
        sheet.view.read(cx).focus_handle(cx).focus(window, cx);
        let returns_to = self.keyboard(window, cx);
        self.open_box(OpenBox::Settings(sheet), returns_to, cx);
    }
}
