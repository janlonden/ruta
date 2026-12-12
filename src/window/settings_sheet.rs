//! The settings sheet in a window, from `docs/design.md`, section "Settings sheet". This module
//! is in the shell. The sheet is a box over the grid, so a window key closes it first and Esc
//! gives the keyboard back to where it was, and the window draws it as a sheet over a veil, as
//! it draws the preview. "Choose theme" from a row of the sheet takes the sheet's place.

use gpui::{AppContext, Context, IntoElement, MouseButton, Window, div, prelude::*};

use super::{Drawn, OpenBox, RutaWindow};
use crate::over_grid::Transition;
use crate::settings_view::{SettingsEvent, SettingsView};

impl RutaWindow {
    /// The settings sheet, while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn settings_sheet(&self) -> Option<&gpui::Entity<SettingsView>> {
        let OpenBox::Settings(subscribed) = self.over_grid.open_box()? else {
            return None;
        };
        Some(&subscribed.view)
    }

    /// Opens the settings sheet over the grid. Its shell and editor without a key in the config
    /// file are the ones a new terminal and "Open in editor" run.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = super::default_editor();
        let shell = self.shell.clone();
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let view = cx.new(|cx| SettingsView::new(shell, &editor, window, cx));
            OpenBox::Settings(Self::open_subscribed_view(
                view,
                window,
                cx,
                |this, event: &SettingsEvent, window, cx| match event {
                    SettingsEvent::OpenConfig => {
                        this.close_box(window, cx);
                        Self::open_config(window, cx);
                    }
                    SettingsEvent::ChooseTheme(appearance) => {
                        this.open_theme_picker_in_sheet(*appearance, window, cx);
                    }
                    SettingsEvent::Dismiss => this.close_box(window, cx),
                },
            ))
        });
    }

    /// The settings sheet over the middle of the grid, behind which the terminals stay drawn
    /// under a veil, or "Choose theme" in its place. A click on the veil closes it.
    pub(super) fn render_settings_sheet(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let Drawn::Sheet(view) = self.drawn_box(cx)? else {
            return None;
        };
        let buttons = [MouseButton::Left];
        let sheet = div().max_w_full().max_h_full().flex().child(view);
        Some(
            Self::veil(&buttons, Self::click_outside_box, cx)
                .flex()
                .justify_center()
                .items_start()
                .child(super::keeps_presses(sheet, &buttons)),
        )
    }
}
