//! The welcome box in a window, from `docs/design.md`, section "Welcome". This module is in the
//! shell. The welcome is a box over the window, so a window key closes it first and Esc gives the
//! keyboard back to where it was.

use gpui::{AppContext, Context, Window};

use super::{OpenBox, RutaWindow};
use crate::over_grid::Transition;
use crate::palette::Scope;
use crate::welcome::ActionRow;
use crate::welcome_view::{WelcomeEvent, WelcomeView};

impl RutaWindow {
    /// The welcome box, while it is open.
    #[cfg(test)]
    pub(crate) fn welcome(&self) -> Option<&gpui::Entity<WelcomeView>> {
        let OpenBox::Welcome(subscribed) = self.over_grid.open_box()? else {
            return None;
        };
        Some(&subscribed.view)
    }

    /// Shows the welcome over the window, as the first launch and "Show welcome" do.
    pub(crate) fn show_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let view = cx.new(WelcomeView::new);
            OpenBox::Welcome(Self::open_subscribed_view(
                view,
                window,
                cx,
                |this, event: &WelcomeEvent, window, cx| {
                    this.close_box(window, cx);
                    match event {
                        WelcomeEvent::Run(ActionRow::TurnOnClaudeNotifications) => {
                            crate::claude_notifications::ask(window, cx);
                        }
                        WelcomeEvent::Run(ActionRow::OpenSettings) => {
                            this.open_palette(Scope::Settings, window, cx);
                        }
                        WelcomeEvent::Run(ActionRow::Close) | WelcomeEvent::Dismiss => {}
                    }
                },
            ))
        });
    }
}
