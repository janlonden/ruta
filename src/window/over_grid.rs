//! What the window draws over its grid: the open box with its view, where it is drawn and the
//! focus handle that gives it the keyboard, and the one place where the window changes
//! `OverGrid` and gives the keyboard where it says. This module is in the shell.

use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Render, Subscription,
    Window, WindowId,
};

use super::{RutaWindow, menu, titles};
use crate::file_search_view::FileSearchView;
use crate::keyboard::Keyboard;
use crate::over_grid::{KeyboardAt, KeyboardTo, Transition};
use crate::palette_view::PaletteView;
use crate::preview_view::PreviewView;
use crate::search_in_files_view::SearchInFilesView;
use crate::settings_view::SettingsView;
use crate::theme_picker_view::ThemePickerView;
use crate::theme_trial::{self, Change};
use crate::welcome_view::WelcomeView;

/// The palette, the file search, the search in files, the context menu, the rename field, the
/// settings sheet, "Choose theme" or the welcome while it is open. These are the boxes over the
/// grid that have the keyboard until they close, and `OverGrid` says when they open and close.
pub(super) enum OpenBox {
    Palette(SubscribedView<PaletteView>),
    FileSearch(SubscribedView<FileSearchView>),
    SearchInFiles(SubscribedView<SearchInFilesView>),
    Menu(menu::OpenMenu),
    Rename(titles::Renaming),
    Settings(SubscribedView<SettingsView>),
    ThemePicker(SubscribedView<ThemePickerView>),
    Welcome(SubscribedView<WelcomeView>),
}

/// A change of what the window draws over its grid.
pub(super) type OverGridTransition = Transition<OpenBox, SubscribedView<PreviewView>>;

/// Where the window draws a box over the grid.
pub(super) enum Drawn {
    /// Over the Toolbar with its field on the Palette field, as the command palette is drawn.
    Palette(AnyView),
    /// Near the top of the grid, as the file search is drawn.
    List(AnyView),
    /// In the middle of the grid, as the settings sheet is drawn.
    Sheet(AnyView),
    /// Where its kind draws it: the context menu at the pointer and the rename field in the
    /// title row.
    ByItsKind,
}

impl OpenBox {
    /// Where the box is drawn. "Choose theme" in the settings sheet's place, `in_place`, is
    /// drawn where the sheet was.
    fn drawn(&self, in_place: bool, cx: &App) -> Drawn {
        self.drawn_with_focus(in_place, cx).0
    }

    /// The focus handle that gives the box the keyboard.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.drawn_with_focus(false, cx).1
    }

    /// Whether the box holds a field that a click elsewhere ends, and that field has the
    /// keyboard: the rename field, or a field of the settings sheet (`docs/design.md`, Sidebar).
    pub(super) fn field_has_keyboard(&self, window: &Window, cx: &App) -> bool {
        match self {
            OpenBox::Rename(renaming) => renaming.focus_handle(cx).is_focused(window),
            OpenBox::Settings(subscribed) => subscribed.view.read(cx).is_editing(),
            OpenBox::Palette(_)
            | OpenBox::FileSearch(_)
            | OpenBox::SearchInFiles(_)
            | OpenBox::Menu(_)
            | OpenBox::ThemePicker(_)
            | OpenBox::Welcome(_) => false,
        }
    }

    /// Where the box is drawn, and the focus handle that gives it the keyboard, from one match,
    /// so a new kind of box names both in one place.
    fn drawn_with_focus(&self, in_place: bool, cx: &App) -> (Drawn, FocusHandle) {
        match self {
            OpenBox::Palette(subscribed) => {
                let (view, focus) = view_with_focus(subscribed, cx);
                (Drawn::Palette(view), focus)
            }
            OpenBox::FileSearch(subscribed) => list(subscribed, cx),
            OpenBox::SearchInFiles(subscribed) => list(subscribed, cx),
            OpenBox::Welcome(subscribed) => list(subscribed, cx),
            OpenBox::ThemePicker(subscribed) if in_place => sheet(subscribed, cx),
            OpenBox::ThemePicker(subscribed) => list(subscribed, cx),
            OpenBox::Settings(subscribed) => sheet(subscribed, cx),
            OpenBox::Menu(open) => (Drawn::ByItsKind, open.focus_handle(cx)),
            OpenBox::Rename(renaming) => (Drawn::ByItsKind, renaming.focus_handle(cx)),
        }
    }
}

/// A box whose view is drawn near the top of the grid, with its focus handle.
fn list<V: Render + Focusable>(subscribed: &SubscribedView<V>, cx: &App) -> (Drawn, FocusHandle) {
    let (view, focus) = view_with_focus(subscribed, cx);
    (Drawn::List(view), focus)
}

/// A box whose view is drawn in the middle of the grid, with its focus handle.
fn sheet<V: Render + Focusable>(subscribed: &SubscribedView<V>, cx: &App) -> (Drawn, FocusHandle) {
    let (view, focus) = view_with_focus(subscribed, cx);
    (Drawn::Sheet(view), focus)
}

fn view_with_focus<V: Render + Focusable>(
    subscribed: &SubscribedView<V>,
    cx: &App,
) -> (AnyView, FocusHandle) {
    (
        subscribed.view.clone().into(),
        subscribed.view.read(cx).focus_handle(cx),
    )
}

/// The view of the palette, the file search, the context menu or the preview while it is
/// open, with the window's subscription to its events. Dropping it ends the subscription.
pub(super) struct SubscribedView<V> {
    pub(super) view: Entity<V>,
    _events: Subscription,
}

impl RutaWindow {
    /// Subscribes to the events of `view` with `on_event`. The caller draws the view and gives
    /// it the keyboard.
    pub(super) fn open_subscribed_view<V, E>(
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_event: impl Fn(&mut Self, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> SubscribedView<V>
    where
        V: EventEmitter<E>,
        E: 'static,
    {
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            on_event(this, event, window, cx);
        });
        SubscribedView {
            view,
            _events: events,
        }
    }

    /// Opens the box that `build` makes, through `open`: `Transition::OpenBox`, or
    /// `Transition::OpenBoxInPlace` for a box that takes the open box's place. Where the
    /// keyboard is comes first, because a box may take the keyboard as it is built.
    pub(super) fn open_box(
        &mut self,
        open: fn(OpenBox) -> OverGridTransition,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<Self>) -> OpenBox,
    ) {
        let at = self.keyboard_at(window, cx);
        let new_box = build(window, cx);
        self.apply_over_grid(open(new_box), at, window, cx);
    }

    /// Closes the box over the grid as Esc does, and gives the keyboard back to where it was
    /// when the box opened.
    pub(super) fn close_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::CloseBox, window, cx);
    }

    /// Closes the box over the grid for a click beside it.
    pub(super) fn click_outside_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_over_grid(Transition::ClickOutside, window, cx);
    }

    /// Changes what is drawn over the grid as `transition` says.
    pub(super) fn change_over_grid(
        &mut self,
        transition: OverGridTransition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.keyboard_at(window, cx);
        self.apply_over_grid(transition, at, window, cx);
    }

    /// Changes what is drawn over the grid as `transition` with the keyboard `at` says, undoes
    /// what each closed box showed outside it, and gives the keyboard where `OverGrid` says.
    fn apply_over_grid(
        &mut self,
        transition: OverGridTransition,
        at: KeyboardAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (over_grid, outcome) = std::mem::take(&mut self.over_grid).apply(transition, at);
        self.over_grid = over_grid;
        let window_id = window.window_handle().window_id();
        for closed in &outcome.closed {
            Self::closed(closed, window_id, cx);
        }
        match outcome.keyboard {
            KeyboardTo::Stay => {}
            KeyboardTo::Box => {
                if let Some(open) = self.over_grid.open_box() {
                    open.focus_handle(cx).focus(window, cx);
                }
            }
            KeyboardTo::Terminal => self.focus_terminal(window, cx),
            KeyboardTo::Sidebar => self.focus_sidebar(window, cx),
            KeyboardTo::SidebarSelecting => self.sidebar_takes_keyboard(window, cx),
            KeyboardTo::Preview => {
                if let Some(preview) = self.preview() {
                    preview.read(cx).keyboard_handle(cx).focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Where the keyboard is outside the boxes over the grid, whether the sidebar is shown, and
    /// where the preview shows.
    fn keyboard_at(&self, window: &Window, cx: &Context<Self>) -> KeyboardAt {
        let keyboard = if self.preview_has_keyboard(window, cx) {
            Keyboard::Preview
        } else if self.sidebar_has_keyboard(window, cx) {
            Keyboard::Sidebar
        } else {
            Keyboard::Grid
        };
        KeyboardAt {
            keyboard,
            sidebar_shown: self.sidebar_state(cx).shown,
            preview_place: self.preview_place(window, cx).unwrap_or_default(),
            window_has_it: self.focus_handle.is_focused(window),
        }
    }

    /// The part of the window that has the keyboard. While a box over the grid has it, this is
    /// the part the box opened from, where the keyboard goes back when the box closes.
    pub(super) fn keyboard(&self, window: &Window, cx: &Context<Self>) -> Keyboard {
        self.over_grid
            .keyboard(self.keyboard_at(window, cx).keyboard)
    }

    /// Undoes what `open` in the window `window_id` showed outside its box: "Choose theme"
    /// shows the theme that is selected in it.
    fn closed(open: &OpenBox, window_id: WindowId, cx: &mut App) {
        if let OpenBox::ThemePicker(_) = open {
            theme_trial::change(Change::PickerClosed(window_id), cx);
        }
    }

    /// Where the open box over the grid is drawn.
    pub(super) fn drawn_box(&self, cx: &App) -> Option<Drawn> {
        let open = self.over_grid.open_box()?;
        Some(open.drawn(self.over_grid.is_in_place(), cx))
    }
}
