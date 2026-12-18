//! The keys bar in a window, from `docs/design.md`, section "Keyboard". This module is in the
//! shell. The window follows the modifiers held down, waits `keys_bar::HOLD` for `⌘` alone, and
//! draws the bar over the bottom of the grid with the keys of `keys_bar::bar_keys`.

use gpui::{
    Context, Div, Edges, ModifiersChangedEvent, MouseDownEvent, Subscription, Window, canvas, div,
    prelude::*, px,
};

use super::RutaWindow;
use crate::command::Platform;
use crate::keys_bar::{self, HOLD, KeysBar};
use crate::look::{self, BAR_GAP, BAR_PADDING_Y, CapsOn, GAP, KEYS_BAR_PADDING_X, SHEET_MARGIN};
use crate::settings;
use crate::terminal_view::modifiers;

impl RutaWindow {
    /// Follows the modifiers held down, which GPUI sends along the path of the keyboard, so the
    /// window's root sees every change.
    pub(super) fn keys_bar_modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = self
            .keys_bar
            .after_modifiers(modifiers(event.modifiers), Platform::current());
        self.set_keys_bar(next, window, cx);
    }

    /// Hides the bar on the next key in `window`, before the key acts. GPUI hands a key that a
    /// binding takes to no key listener, so the window intercepts the keys of every window and
    /// follows its own.
    pub(super) fn hide_keys_bar_on_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let this = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        cx.intercept_keystrokes(move |_, window, cx| {
            if window.window_handle().window_id() != window_id {
                return;
            }
            // The update fails only once the window is closed, and then nothing shows.
            this.update(cx, |this, cx| this.hide_keys_bar(window, cx))
                .ok();
        })
    }

    /// Shows the bar until the next key or click, as "Show the keys" does.
    pub(super) fn show_keys_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_keys_bar(KeysBar::Shown, window, cx);
    }

    /// Hides the bar and ends the wait for the hold.
    pub(super) fn hide_keys_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_keys_bar(KeysBar::Hidden, window, cx);
    }

    /// Shows or hides the bar as `next` says, and waits for the hold while it is `Waiting`.
    fn set_keys_bar(&mut self, next: KeysBar, window: &mut Window, cx: &mut Context<Self>) {
        if next == self.keys_bar {
            return;
        }
        self.keys_bar_wait = (next == KeysBar::Waiting).then(|| {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(HOLD).await;
                // The update fails only once the window is closed, and then nothing shows.
                this.update(cx, |this, cx| {
                    this.keys_bar = this.keys_bar.after_hold();
                    cx.notify();
                })
                .ok();
            })
        });
        self.keys_bar = next;
        cx.notify();
    }

    /// The keys bar while it shows, for the grid's column whose padding around the grid is
    /// `padding`: in the middle of the grid, the sheet's margin from its sides, and the sheet's
    /// margin above the window's bottom edge or above the Shelf. The grid's bottom lies a gap
    /// above the terminals' bottom edges. While the bar shows or waits for the hold, a press of
    /// any mouse button hides it and goes on to what lies under it, also under a box over the
    /// grid, whose layer keeps the press from the window's root.
    pub(super) fn render_keys_bar(&self, padding: Edges<f32>, cx: &Context<Self>) -> Option<Div> {
        if self.keys_bar == KeysBar::Hidden {
            return None;
        }
        let this = cx.entity();
        let hides_on_press = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                    if phase.capture() {
                        this.update(cx, |this, cx| this.hide_keys_bar(window, cx));
                    }
                });
            },
        );
        Some(
            div()
                .absolute()
                .left(px(padding.left + SHEET_MARGIN))
                .right(px(padding.right + SHEET_MARGIN))
                .bottom(px(padding.bottom + SHEET_MARGIN - GAP))
                .flex()
                .justify_center()
                .child(hides_on_press)
                .when(self.keys_bar.is_shown(), |place| {
                    place.child(Self::keys_bar(cx))
                }),
        )
    }

    /// The bar with the keys of the config file as it is now.
    fn keys_bar(cx: &Context<Self>) -> Div {
        let keys = keys_bar::bar_keys(settings::config(cx), Platform::current());
        look::label_text(look::box_over_grid(cx), cx)
            .debug_selector(|| "keys-bar".into())
            .max_w_full()
            .min_h(px(look::bar_height(cx)))
            .py(px(BAR_PADDING_Y))
            .px(px(KEYS_BAR_PADDING_X))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_y(px(BAR_GAP))
            .gap_x(px(KEYS_BAR_PADDING_X))
            .children(keys.into_iter().map(|key| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(BAR_GAP))
                    .children(
                        key.keys
                            .iter()
                            .map(|label| look::key_caps(label, CapsOn::Surface, cx)),
                    )
                    .child(key.label)
            }))
    }
}
