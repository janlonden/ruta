//! The update pill at the right end of the toolbar and what the palette's entries of an Update
//! do (`docs/design.md`, Updates). This module is in the shell.

use gpui::{App, Context, IntoElement, MouseButton, SharedString, Window, div, prelude::*, px};
use gpui_kit::component::tooltip::Tooltip;

use super::RutaWindow;
use crate::actions::Restart;
use crate::look::{self, MINIMIZED_BAR_PADDING, UPDATE_PILL_ICON};
use crate::toolbar::UpdatePill;
use crate::update::Offer;
use crate::updates;

impl RutaWindow {
    /// The update pill, with `label` or, as `pill` says, its icon and `label` in a tooltip. A
    /// click on it installs the Update, or restarts Ruta once an install changed the program
    /// file.
    pub(super) fn render_update_pill(
        label: SharedString,
        pill: UpdatePill,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let shown = match pill {
            UpdatePill::Label => label.clone(),
            UpdatePill::Icon => UPDATE_PILL_ICON.into(),
        };
        div()
            .id("update-pill")
            .debug_selector(|| format!("update-pill: {label}"))
            .flex_none()
            .mr(px(MINIMIZED_BAR_PADDING))
            .child(
                look::pill(shown, None, look::theme(cx), cx)
                    .debug_selector(|| "update-pill".into()),
            )
            .when(pill == UpdatePill::Icon, |element| {
                element.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // The toolbar under the pill would start to move the window.
                    cx.stop_propagation();
                    if matches!(updates::offer(cx), Some(Offer::Restart(_))) {
                        window.dispatch_action(Box::new(Restart), cx);
                    } else {
                        this.install_update(window, cx);
                    }
                }),
            )
    }

    /// Installs the Update, from a click on the update pill or the palette's "Install Ruta".
    #[expect(
        clippy::unused_self,
        reason = "the install terminal, which opens in this window, is not built yet"
    )]
    pub(super) fn install_update(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// Opens the page of the Update's Release in the browser.
    pub(super) fn open_release_notes(cx: &App) {
        if let Some(update) = updates::update(cx) {
            cx.open_url(&update.url);
        }
    }
}
