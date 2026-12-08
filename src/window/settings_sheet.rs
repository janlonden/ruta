//! The settings sheet in a window, from `docs/design.md`, section "Settings sheet". This module
//! is in the shell. The sheet is a box over the grid, so a window key closes it first and Esc
//! gives the keyboard back to where it was, and the window draws it as a sheet over a veil, as
//! it draws the preview. "Choose theme" from a row of the sheet takes the sheet's place.

use gpui::{AnyView, AppContext, Context, IntoElement, MouseButton, Window, div, prelude::*, px};

use super::{OpenBox, RutaWindow};
use crate::command::Platform;
use crate::editor;
use crate::look::{self, SHEET_MARGIN, VEIL_OPACITY};
use crate::settings_view::{SettingsEvent, SettingsView};

impl RutaWindow {
    /// The settings sheet, while it is open.
    pub(super) fn settings_sheet(&self) -> Option<&gpui::Entity<SettingsView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::Settings(subscribed) => Some(&subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::ThemePicker(_)
            | OpenBox::Welcome(_) => None,
        }
    }

    /// Opens the settings sheet over the grid. Its shell and editor without a key in the config
    /// file are the ones a new terminal and "Open in editor" run.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let environment = std::env::var("EDITOR").ok();
        let editor = editor::default_editor(Platform::current(), environment.as_deref());
        let shell = self.shell.clone();
        let returns_to = self.keyboard(window, cx);
        let view = cx.new(|cx| SettingsView::new(shell, editor, window, cx));
        let sheet = Self::open_subscribed_view(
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
        );
        self.open_box(OpenBox::Settings(sheet), returns_to, cx);
    }

    /// The settings sheet over the middle of the grid, behind which the terminals stay drawn
    /// under a veil, or "Choose theme" in its place. A click on the veil closes it.
    pub(super) fn render_settings_sheet(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let view: AnyView = match (self.settings_sheet(), self.theme_picker_in_sheet()) {
            (Some(sheet), _) => sheet.clone().into(),
            (None, Some(picker)) => picker.clone().into(),
            (None, None) => return None,
        };
        let buttons = [MouseButton::Left];
        let veil = look::hsla(look::theme(cx).window_background).opacity(VEIL_OPACITY);
        let sheet = div().max_h_full().flex().child(view);
        Some(
            Self::closing_layer(&buttons, Self::close_box, cx)
                .bg(veil)
                .p(px(SHEET_MARGIN))
                .flex()
                .justify_center()
                .items_start()
                .child(super::keeps_presses(sheet, &buttons)),
        )
    }
}
