//! The context menu in a window, from `docs/design.md`, section "Mouse". This module is in the
//! shell.

use gpui::{
    AppContext, Context, FocusHandle, IntoElement, MouseButton, Pixels, Point, Window, deferred,
    div, prelude::*, px,
};

use super::{Overlay, RutaWindow, sidebar};
use crate::actions::action;
use crate::arrangement::Arrangement;
use crate::command::Platform;
use crate::confirmation_view::ask_before_ending;
use crate::grid::TerminalId;
use crate::look::MENU_MARGIN;
use crate::menu::{self, Choice, Menu};
use crate::menu_view::{self, MenuEvent, MenuView};
use crate::pointer::{Area, Position};
use crate::settings;

/// The menu while it is open.
pub(super) struct OpenMenu {
    overlay: Overlay<MenuView>,
    /// Where the right-click was, in window coordinates.
    position: Position,
    /// Where the keyboard was when the menu opened, and where it returns when the menu closes.
    returns_to: Option<FocusHandle>,
}

impl RutaWindow {
    /// The context menu, while it is open.
    #[cfg(test)]
    pub(crate) fn menu(&self) -> Option<&gpui::Entity<MenuView>> {
        self.menu.as_ref().map(|open| &open.overlay.view)
    }

    /// Opens a right-click on a terminal's title row: the terminal gets the focus, and the
    /// menu opens at the pointer.
    pub(super) fn open_terminal_menu(
        &mut self,
        id: TerminalId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_on(id, window, cx);
        let menu = Menu::for_terminal(settings::config(cx), Platform::current());
        self.open_menu(menu, position, window, cx);
    }

    /// Opens the context menu of a minimized terminal at the pointer.
    pub(super) fn open_minimized_menu(
        &mut self,
        id: TerminalId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.arrangement.minimized().iter().position(|&m| m == id) else {
            return;
        };
        let menu = Menu::for_minimized(id, index, settings::config(cx), Platform::current());
        self.open_menu(menu, position, window, cx);
    }

    /// Opens the menu of the selected sidebar entry.
    pub(super) fn open_sidebar_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.sidebar_view().read(cx).selected_path() else {
            return;
        };
        let menu = Menu::for_sidebar_entry(path, settings::config(cx), Platform::current());
        self.open_menu(menu, position, window, cx);
    }

    fn open_menu(
        &mut self,
        menu: Menu,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let returns_to = window.focused(cx);
        let view = cx.new(|cx| MenuView::new(menu, cx));
        let overlay =
            Self::open_overlay(view, window, cx, |this, event: &MenuEvent, window, cx| {
                this.close_menu(window, cx);
                if let MenuEvent::Run(choice) = event {
                    this.run_choice(choice.clone(), window, cx);
                }
            });
        self.menu = Some(OpenMenu {
            overlay,
            position: Position {
                x: f32::from(position.x),
                y: f32::from(position.y),
            },
            returns_to,
        });
        cx.notify();
    }

    /// Closes the menu and gives the keyboard back to where it was.
    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.menu.take() else {
            return;
        };
        match open.returns_to {
            Some(handle) => handle.focus(window, cx),
            None => self.focus_terminal(window, cx),
        }
        cx.notify();
    }

    fn run_choice(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        match choice {
            Choice::Command(command) => window.dispatch_action(action(command), cx),
            Choice::Restore(id) => self.restore(id, window, cx),
            Choice::CloseMinimized(id) => self.close_with_confirmation(id, window, cx),
            Choice::CopyPath(path) => Self::copy_path_of(&path, cx),
            Choice::OpenInEditor(path) => self.open_in_editor_at(&path, window, cx),
            Choice::Handoff(kind, path) => sidebar::hand_off(kind, &path, cx),
        }
    }

    /// Closes a terminal. When a command runs in it, asks first.
    pub(super) fn close_with_confirmation(
        &mut self,
        id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let running = self
            .terminal(id)
            .is_some_and(|view| view.read(cx).pty().has_running_command());
        if !running {
            self.remove_terminal(id, Arrangement::close, window, cx);
            return;
        }
        let close = ask_before_ending(
            "A command is running in this terminal.",
            "Closing the terminal ends it.",
            "Close",
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if close.await {
                // The update fails only once the window is closed, which ends the terminal too.
                this.update_in(cx, |this, window, cx| {
                    this.remove_terminal(id, Arrangement::close, window, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// The menu at the pointer, over a backdrop that a click anywhere closes. The menu stays
    /// inside the window.
    pub(super) fn render_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let open = self.menu.as_ref()?;
        let view = &open.overlay.view;
        let size = Area {
            width: menu_view::width(cx),
            height: menu_view::height(view.read(cx).menu().items().len(), cx),
        };
        let viewport = window.viewport_size();
        let viewport = Area {
            width: f32::from(viewport.width),
            height: f32::from(viewport.height),
        };
        let at = menu::placed(open.position, size, viewport, MENU_MARGIN);
        let menu = div()
            .absolute()
            .left(px(at.x))
            .top(px(at.y))
            .child(view.clone());
        Some(deferred(Self::backdrop(
            menu,
            &[MouseButton::Left, MouseButton::Right],
            Self::close_menu,
            cx,
        )))
    }
}
