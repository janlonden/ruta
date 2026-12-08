//! The welcome box in a window, from `docs/design.md`, section "Welcome". This module is in the
//! shell. The welcome is a box over the grid, so a window key closes it first and Esc gives the
//! keyboard back to where it was.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow};
use crate::welcome::ActionRow;
use crate::welcome_view::{WelcomeEvent, WelcomeView};

impl RutaWindow {
    /// The welcome box, while it is open.
    #[cfg(test)]
    pub(crate) fn welcome(&self) -> Option<&gpui::Entity<WelcomeView>> {
        match &self.over_grid.as_ref()?.open {
            OpenBox::Welcome(subscribed) => Some(&subscribed.view),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::Rename(_)
            | OpenBox::Settings(_)
            | OpenBox::ThemePicker(_) => None,
        }
    }

    /// Shows the welcome over the grid, as the first launch and "Show welcome" do.
    pub(crate) fn show_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let returns_to = self.keyboard(window, cx);
        let view = cx.new(WelcomeView::new);
        let welcome = Self::open_subscribed_view(
            view,
            window,
            cx,
            |this, event: &WelcomeEvent, window, cx| {
                this.close_box(window, cx);
                match event {
                    WelcomeEvent::Run(ActionRow::TurnOnClaudeNotifications) => {
                        crate::claude_notifications::ask(window, cx);
                    }
                    WelcomeEvent::Run(ActionRow::OpenSettings) => this.open_settings(window, cx),
                    WelcomeEvent::Run(ActionRow::Close) | WelcomeEvent::Dismiss => {}
                }
            },
        );
        self.open_box(OpenBox::Welcome(welcome), returns_to, cx);
    }
}
