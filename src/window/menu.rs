//! The context menu in a window, from `docs/design.md`, section "Mouse". This module is in the
//! shell.

use gpui::{
    App, AppContext, ClipboardItem, Context, FocusHandle, Focusable, IntoElement, MouseButton,
    Pixels, Point, Window, deferred, div, prelude::*, px,
};

use super::{OpenBox, RutaWindow, SubscribedView, sidebar};
use crate::actions::action;
use crate::command::Platform;
use crate::confirmation_view::ask_before_ending;
use crate::grid::TerminalId;
use crate::look::MENU_MARGIN;
use crate::menu::{self, Choice, Menu};
use crate::menu_view::{self, MenuEvent, MenuView};
use crate::over_grid::Transition;
use crate::pointer::{Area, Position};
use crate::settings;
use crate::terminal_view::TerminalView;

/// The menu while it is open.
pub(super) struct OpenMenu {
    subscribed: SubscribedView<MenuView>,
    /// Where the right-click was, in window coordinates.
    position: Position,
}

impl OpenMenu {
    /// The focus handle that gives the menu the keyboard.
    pub(super) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.subscribed.view.read(cx).focus_handle(cx)
    }
}

impl RutaWindow {
    /// The context menu, while it is open.
    #[cfg(all(test, unix))]
    pub(super) fn menu(&self) -> Option<&gpui::Entity<MenuView>> {
        self.open_menu().map(|open| &open.subscribed.view)
    }

    fn open_menu(&self) -> Option<&OpenMenu> {
        let OpenBox::Menu(open) = self.over_grid.open_box()? else {
            return None;
        };
        Some(open)
    }

    /// Opens `menu` for a right-click on a terminal's title row or text: the terminal gets the
    /// focus, and the menu opens at the pointer.
    pub(super) fn open_terminal_menu(
        &mut self,
        id: TerminalId,
        menu: Menu,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_on(id, window, cx);
        self.show_menu(menu, position, window, cx);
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
        self.show_menu(menu, position, window, cx);
    }

    /// Opens the menu of the selected sidebar entry.
    pub(super) fn open_sidebar_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sidebar = self.sidebar(cx);
        let (Some(path), Some(folder)) = (sidebar.selected_path(), sidebar.selected_folder_path())
        else {
            return;
        };
        let menu = Menu::for_sidebar_entry(path, folder, settings::config(cx), Platform::current());
        self.show_menu(menu, position, window, cx);
    }

    fn show_menu(
        &mut self,
        menu: Menu,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_box(Transition::OpenBox, window, cx, |window, cx| {
            let view = cx.new(|cx| MenuView::new(menu, cx));
            let subscribed = Self::open_subscribed_view(
                view,
                window,
                cx,
                |this, event: &MenuEvent, window, cx| {
                    this.close_box(window, cx);
                    if let MenuEvent::Run(choice) = event {
                        this.run_choice(choice.clone(), window, cx);
                    }
                },
            );
            OpenBox::Menu(OpenMenu {
                subscribed,
                position: Position {
                    x: f32::from(position.x),
                    y: f32::from(position.y),
                },
            })
        });
    }

    fn run_choice(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        match choice {
            Choice::Command(command) => window.dispatch_action(action(command), cx),
            Choice::Restore(id) => self.restore(id, window, cx),
            Choice::CloseMinimized(id) => self.close_with_confirmation(id, window, cx),
            Choice::CopyPath(path) => Self::copy_path_of(&path, cx),
            Choice::OpenInEditor(path) => self.open_in_editor_at(&path, window, cx),
            Choice::NewTerminalIn(folder) => self.new_terminal_in(&folder, window, cx),
            Choice::Handoff(kind, path) => sidebar::hand_off(kind, &path, cx),
            Choice::OpenLink(target) => {
                if let Some(view) = self.focused_view().cloned() {
                    view.update(cx, |_, cx| TerminalView::open_target(target, cx));
                }
            }
            Choice::CopyLink(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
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
            self.close_terminal(id, window, cx);
            return;
        }
        let close = ask_before_ending(
            "A command is running in this terminal.",
            Some("Closing the terminal ends it."),
            "Close",
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if close.await {
                // The update fails only once the window is closed, which ends the terminal too.
                this.update_in(cx, |this, window, cx| {
                    this.close_terminal(id, window, cx);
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
        let open = self.open_menu()?;
        let view = &open.subscribed.view;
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
            Self::click_outside_box,
            cx,
        )))
    }
}
