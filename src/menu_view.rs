//! The context menu, drawn at the pointer. This module is in the shell. The view shows the list
//! and takes the keys of the palette, and emits the item that runs, which the window carries
//! out after it closes the menu.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window, div,
    prelude::*, px,
};

use crate::actions::PALETTE_CONTEXT;
use crate::list_view::{ListEmitter, chosen_on_click, with_list_keys};
use crate::list_view::{row, with_label_and_key};
use crate::look::{self, LIST_PADDING, MENU_WIDTH, ROW_HEIGHT};
use crate::menu::{Choice, Menu};

/// The width of the menu.
pub(crate) fn width(cx: &App) -> f32 {
    look::scaled(MENU_WIDTH, cx)
}

/// The height of a menu with `items` items.
pub(crate) fn height(items: usize, cx: &App) -> f32 {
    items as f32 * look::scaled(ROW_HEIGHT, cx) + 2. * LIST_PADDING
}

/// What the context menu asks of the window.
pub(crate) enum MenuEvent {
    Run(Choice),
    Dismiss,
}

/// The context menu at the pointer.
pub(crate) struct MenuView {
    menu: Menu,
    focus_handle: FocusHandle,
}

impl EventEmitter<MenuEvent> for MenuView {}

impl MenuView {
    /// A view of `menu`.
    pub(crate) fn new(menu: Menu, cx: &mut Context<Self>) -> MenuView {
        MenuView {
            menu,
            focus_handle: cx.focus_handle(),
        }
    }

    /// The entries and the selection.
    pub(crate) fn menu(&self) -> &Menu {
        &self.menu
    }
}

impl ListEmitter for MenuView {
    type List = Menu;
    type Event = MenuEvent;

    fn list_mut(&mut self) -> &mut Menu {
        &mut self.menu
    }

    fn chosen(&self, choice: Choice) -> MenuEvent {
        MenuEvent::Run(choice)
    }

    fn dismissed(&self) -> MenuEvent {
        MenuEvent::Dismiss
    }
}

impl Focusable for MenuView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MenuView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let selected = self.menu.selected_index();
        let rows = self.menu.items().iter().enumerate().map(|(index, item)| {
            row(("menu-item", index), index == selected, &theme, cx)
                .debug_selector(move || format!("menu-item-{index}"))
                .map(|row| chosen_on_click(row, item.choice.clone(), cx))
                .map(|row| {
                    let label = div()
                        .debug_selector(move || format!("menu-item-label-{index}"))
                        .child(item.label);
                    with_label_and_key(row, label, item.key.as_ref(), cx)
                })
        });
        look::label_text(look::box_over_grid(cx), cx)
            .debug_selector(|| "menu".into())
            .key_context(PALETTE_CONTEXT)
            .track_focus(&self.focus_handle)
            .map(|menu| with_list_keys(menu, cx))
            .w(px(width(cx)))
            .flex()
            .flex_col()
            .p(px(LIST_PADDING))
            .children(rows)
    }
}
