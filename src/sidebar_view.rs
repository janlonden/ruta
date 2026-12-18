//! The sidebar, on the left of the window under the toolbar, from `docs/design.md`, section
//! "Sidebar". This module is in the shell. The view draws the entries that `SidebarListing`
//! keeps, takes the sidebar's keys and clicks, and emits what Enter opens, which the window
//! shows in the preview.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, Pixels, Point, Render, ScrollStrategy, SharedString, Subscription,
    UniformListScrollHandle, Window, div, point, prelude::*, px, uniform_list,
};

use crate::actions::{
    CloseFolder, LeaveSidebar, OpenEntry, OpenFolder, SIDEBAR_CONTEXT, SelectNextEntry,
    SelectPreviousEntry,
};
use crate::list_view;
use crate::look::parts::controls::{
    SegmentsHeight, segment, segment_width, segments, segments_room,
};
use crate::look::parts::icon;
use crate::look::{
    self, ARROW_GAP, ENTRY_PADDING, Icon, PART_GAP, ROW_CORNER, SIDEBAR_INSET, SIDEBAR_RIGHT_INSET,
    SIDEBAR_SWITCH_GAP, SIDEBAR_TOP_INSET,
};
use crate::pointer::Position;
use crate::sidebar::{
    Effect, EntryMark, Line, Press, SelectedLine, ShownEntry, Sidebar, Target, View,
};
use crate::sidebar_listing::SidebarListing;
use crate::sidebar_width;
use crate::typing::typed;
use crate::window;

/// A sidebar entry while it is dragged, which a drop on a terminal types as a path
/// (`docs/design.md`, Mouse). GPUI takes the value of every row on every frame, so it shares
/// the row's name and the lines of the view and copies neither. The lines tell the drop
/// whether the sidebar still shows the lines that the drag started from.
#[derive(Clone)]
pub(crate) struct DraggedEntry {
    /// The entry's index in `lines`.
    pub(crate) index: usize,
    /// The lines of the view that the entry was dragged from.
    pub(crate) lines: Rc<[Line]>,
    /// The name the row shows, which follows the pointer.
    name: Arc<str>,
}

impl Render for DraggedEntry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The box is an entry's height and corner with the name in its middle, as the entry
        // it left.
        look::root_text(look::box_over_grid(cx), cx)
            .debug_selector(|| "sidebar-dragged-entry".into())
            .h(px(look::control_height(cx)))
            .rounded(px(ROW_CORNER))
            .flex()
            .items_center()
            .px(px(ENTRY_PADDING))
            .child(
                div()
                    .debug_selector(|| "sidebar-dragged-name".into())
                    .child(SharedString::from(Arc::clone(&self.name))),
            )
    }
}

/// The label of the file tree's segment in the sidebar's switch.
const FILES_LABEL: &str = "Files";

/// What the sidebar asks of the window.
pub(crate) enum SidebarEvent {
    Open(Target),
    /// A click selected a file or a change. The window replaces an open preview with it.
    Clicked(Target),
    /// A right-click selected an entry, and its context menu opens at the pointer.
    Menu(Point<Pixels>),
    /// Esc: the keyboard goes back to the focused terminal.
    Leave,
}

/// The sidebar's list of entries, its keys and its scroll. `SidebarListing` holds what it
/// lists.
pub(crate) struct SidebarView {
    listing: Entity<SidebarListing>,
    focus_handle: FocusHandle,
    scroll: UniformListScrollHandle,
    /// Where the selection was at the last change of the listing.
    selected_line: Option<SelectedLine>,
    _listing_changes: Subscription,
}

impl EventEmitter<SidebarEvent> for SidebarView {}

impl SidebarView {
    /// The view of `listing`. It scrolls the selected entry into sight whenever the
    /// selection moves.
    pub(crate) fn new(listing: Entity<SidebarListing>, cx: &mut Context<Self>) -> SidebarView {
        let listing_changes = cx.observe(&listing, |this, _, cx| {
            this.scroll_to_selection(cx);
            cx.notify();
        });
        SidebarView {
            listing,
            focus_handle: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            selected_line: None,
            _listing_changes: listing_changes,
        }
    }

    /// How far the list has scrolled, in pixels.
    #[cfg(all(test, unix))]
    pub(crate) fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.0.borrow().base_handle.offset().y)
    }

    /// Gives the sidebar the keyboard, with the first entry selected when none is.
    pub(crate) fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_first_if_none, cx);
        self.focus_handle.focus(window, cx);
    }

    /// Replaces the sidebar with what `change` makes of it.
    fn change(&mut self, change: impl FnOnce(Sidebar) -> Sidebar, cx: &mut Context<Self>) {
        self.listing
            .update(cx, |listing, cx| listing.change(change, cx));
    }

    /// Replaces the sidebar with what `change` makes of it, and carries out the effect.
    fn act(&mut self, change: impl FnOnce(Sidebar) -> (Sidebar, Effect), cx: &mut Context<Self>) {
        let effect = self
            .listing
            .update(cx, |listing, cx| listing.act(change, cx));
        match effect {
            // The listing lists again by itself.
            Effect::None | Effect::Relist => {}
            Effect::Open(target) => cx.emit(SidebarEvent::Open(target)),
            Effect::Clicked(target) => cx.emit(SidebarEvent::Clicked(target)),
            Effect::Menu(at) => cx.emit(SidebarEvent::Menu(point(px(at.x), px(at.y)))),
        }
    }

    fn scroll_to_selection(&mut self, cx: &App) {
        let selected_line = self.listing.read(cx).sidebar().selected_line();
        let before = std::mem::replace(&mut self.selected_line, selected_line);
        if let Some(line) = SelectedLine::scroll_target(before, selected_line) {
            self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
        }
    }

    fn select_next(&mut self, _: &SelectNextEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_next, cx);
    }

    fn select_previous(&mut self, _: &SelectPreviousEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.change(Sidebar::select_previous, cx);
    }

    fn open_folder(&mut self, _: &OpenFolder, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::right, cx);
    }

    fn close_folder(&mut self, _: &CloseFolder, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::left, cx);
    }

    fn open_entry(&mut self, _: &OpenEntry, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Sidebar::confirm, cx);
    }

    /// A press on the entry at `index` of the list. It moves the keyboard here, and the
    /// sidebar decides what else the press does.
    fn pressed(&mut self, index: usize, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        self.act(|sidebar| sidebar.press(index, press), cx);
    }

    /// A typed letter jumps to an entry. The executor's clock, unlike `Instant::now`, moves
    /// only when a test moves it.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = typed(event) else {
            return;
        };
        let now = cx.background_executor().now();
        self.change(|sidebar| sidebar.type_text(text, now), cx);
        cx.stop_propagation();
    }

    /// The switch of the sidebar's two views at its top: "Files", and "Changes" with the number
    /// of changed files. A click on a segment shows its view (`docs/design.md`, Sidebar). When
    /// the switch is too narrow for both labels, "Changes" starts with an ellipsis and keeps
    /// its number.
    fn render_switch(sidebar: &Sidebar, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let current = sidebar.view();
        let changes = SharedString::from(Arc::clone(sidebar.changes_label()));
        let changes_least = window::shown_sidebar_width(window, cx).map(|width| {
            sidebar_width::changes_segment_least(
                segments_room(width - SIDEBAR_INSET - SIDEBAR_RIGHT_INSET),
                segment_width(FILES_LABEL, current == View::FileTree, window, cx),
                segment_width(&changes, current == View::ChangesList, window, cx),
            )
        });
        let shown_view = |view: View, segment: gpui::Div, selector: &'static str| {
            segment
                .flex_1()
                .debug_selector(|| selector.into())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        // The sidebar under the switch would take the keyboard from the
                        // focused terminal. From an open field it takes it, so the field
                        // writes or cancels.
                        if window::terminal_has_keyboard(window, cx) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                        this.change(|sidebar| sidebar.switch_to(view), cx);
                    }),
                )
        };
        let files = shown_view(
            View::FileTree,
            segment(FILES_LABEL, current == View::FileTree, cx),
            "sidebar-segment-files",
        );
        let changes_label = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .child(changes);
        let changes = shown_view(
            View::ChangesList,
            segment(changes_label, current == View::ChangesList, cx),
            "sidebar-segment-changes",
        )
        .when_some(changes_least, |segment, least| segment.min_w(px(least)));
        div()
            .flex_none()
            .pl(px(SIDEBAR_INSET))
            .pr(px(SIDEBAR_RIGHT_INSET))
            .pb(px(SIDEBAR_SWITCH_GAP))
            .child(
                segments(SegmentsHeight::Control, [files, changes], cx)
                    .debug_selector(|| "sidebar-switch".into()),
            )
    }
}

impl Focusable for SidebarView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let dim = theme.dim;
        let focused = self.focus_handle.contains_focused(window, cx);
        let sidebar = self.listing.read(cx).sidebar();
        let lines = Rc::clone(sidebar.lines());
        let selected = sidebar.selected();
        let message = sidebar
            .message()
            .map(|message| SharedString::from(Arc::clone(message)));
        // The selected entry has a faint fill, and a box's background while the sidebar has
        // the keyboard (`docs/design.md`, Look).
        let selection = if focused {
            look::hsla(theme.box_background)
        } else {
            look::selection(&theme, theme.window_background)
        };
        let switch = Self::render_switch(sidebar, window, cx);
        let count = lines.len();
        let line_height = look::control_height(cx);
        let view = cx.entity();
        let list = uniform_list("sidebar", count, move |range, _, cx| {
            let theme = &theme;
            range
                .map(|line| {
                    // The line spans the sidebar, and the entry inside it ends short of both
                    // edges.
                    let line_div = div()
                        .h(px(line_height))
                        .w_full()
                        .pl(px(SIDEBAR_INSET))
                        .pr(px(SIDEBAR_RIGHT_INSET));
                    let inner = div().size_full().flex().items_center();
                    match &lines[line] {
                        Line::Heading(heading) => line_div.child(
                            inner
                                .debug_selector(move || format!("sidebar-heading-{line}"))
                                .px(px(ENTRY_PADDING))
                                .text_color(look::hsla(theme.dim))
                                .child(*heading),
                        ),
                        Line::Entry { index, shown } => line_div.child(render_entry(
                            inner,
                            &Click {
                                view: view.clone(),
                                index: *index,
                            },
                            &lines,
                            shown,
                            theme,
                            (selected == Some(*index)).then_some(selection),
                            cx,
                        )),
                    }
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        div()
            .key_context(SIDEBAR_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::close_folder))
            .on_action(cx.listener(Self::open_entry))
            .on_action(cx.listener(|_, _: &LeaveSidebar, _, cx| cx.emit(SidebarEvent::Leave)))
            .on_key_down(cx.listener(Self::key_down))
            .size_full()
            .flex()
            .flex_col()
            .pt(px(SIDEBAR_TOP_INSET))
            .pb(px(SIDEBAR_INSET))
            .child(switch)
            .child(list)
            .children(message.map(|message| {
                div()
                    .flex_none()
                    .pt(px(SIDEBAR_INSET))
                    .pl(px(SIDEBAR_INSET + ENTRY_PADDING))
                    .pr(px(SIDEBAR_RIGHT_INSET + ENTRY_PADDING))
                    .text_color(look::hsla(dim))
                    .child(message)
            }))
    }
}

/// What a click on an entry needs: the view to tell, and the entry's index.
struct Click {
    view: gpui::Entity<SidebarView>,
    index: usize,
}

impl Click {
    /// A handler for both buttons that tells the view where the press landed.
    fn handler(&self, on_arrow: bool) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let (view, index) = (self.view.clone(), self.index);
        move |event, window, cx| {
            let press = match event.button {
                MouseButton::Left => Press::Left {
                    on_arrow,
                    clicks: event.click_count,
                },
                MouseButton::Right => Press::Right {
                    at: Position {
                        x: f32::from(event.position.x),
                        y: f32::from(event.position.y),
                    },
                },
                MouseButton::Middle | MouseButton::Navigate(_) => return,
            };
            view.update(cx, |this, cx| this.pressed(index, press, window, cx));
            // The sidebar would take the keyboard back from a menu that opened.
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

/// One entry, with the background `selection` when it is the selected one. The selected
/// entry keeps it under the pointer, because GPUI draws the hover's over it.
fn render_entry(
    line: gpui::Div,
    click: &Click,
    lines: &Rc<[Line]>,
    shown: &ShownEntry,
    theme: &crate::colors::Theme,
    selection: Option<Hsla>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let text_color = theme.text(shown.dim);
    let indent = look::sidebar_indent(cx);
    let hover = look::selection(theme, theme.window_background);
    let index = click.index;
    line.id(("sidebar-entry", index))
        .debug_selector(move || format!("sidebar-entry-{index}"))
        .cursor_pointer()
        .when(selection.is_none(), |line| {
            line.hover(move |line| line.bg(hover))
        })
        .on_mouse_down(MouseButton::Left, click.handler(false))
        .on_mouse_down(MouseButton::Right, click.handler(false))
        .on_drag(
            DraggedEntry {
                index,
                lines: Rc::clone(lines),
                name: Arc::clone(&shown.text),
            },
            |entry, _, _, cx| cx.new(|_| entry.clone()),
        )
        .rounded(px(ROW_CORNER))
        .when_some(selection, gpui::Styled::bg)
        .text_color(look::hsla(text_color))
        .pl(px(ENTRY_PADDING + shown.depth as f32 * indent))
        .pr(px(ENTRY_PADDING))
        .gap(px(PART_GAP))
        .child(render_mark(&shown.mark, click, theme, cx))
        .child(
            // The name takes the room it needs first, so a change's folder is cut before it
            // (`docs/design.md`, Sidebar).
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(PART_GAP))
                .child(
                    list_view::name_cell(&shown.name)
                        .debug_selector(move || format!("sidebar-name-{index}")),
                )
                .children(
                    shown
                        .folder_and_old_path
                        .as_ref()
                        .and_then(|folder| list_view::folder_cell(folder, theme)),
                ),
        )
        .children(shown.lines.as_ref().map(|counts| {
            div()
                .flex_none()
                .flex()
                .gap(px(PART_GAP))
                .child(
                    div()
                        .text_color(look::hsla(theme.green()))
                        .child(SharedString::from(&counts.added)),
                )
                .child(
                    div()
                        .text_color(look::hsla(theme.red()))
                        .child(SharedString::from(&counts.removed)),
                )
        }))
}

/// What an entry shows before its name: a change's status letter, or in the file tree the
/// arrow of a folder, or the room of one, and the icon of a folder or a file. A press on a
/// folder's arrow opens or closes the folder.
fn render_mark(
    mark: &EntryMark,
    click: &Click,
    theme: &crate::colors::Theme,
    cx: &App,
) -> gpui::Div {
    let index = click.index;
    let dim = look::hsla(theme.dim);
    let part = div()
        .flex_none()
        .flex()
        .items_center()
        .text_color(dim)
        .debug_selector(move || format!("sidebar-mark-{index}"));
    let (arrow, shown) = match mark {
        EntryMark::Status(status) => return part.child(SharedString::from(status)),
        EntryMark::Folder { open } => (
            Some(if *open { Icon::Down } else { Icon::Right }),
            Icon::Folder,
        ),
        EntryMark::File => (None, Icon::File),
    };
    let arrow_width = px(look::parts::icon_size(cx));
    part.gap(px(ARROW_GAP))
        .child(match arrow {
            Some(arrow) => div()
                .flex_none()
                .debug_selector(move || format!("sidebar-arrow-{index}"))
                .on_mouse_down(MouseButton::Left, click.handler(true))
                .child(icon(arrow, dim, cx)),
            None => div().flex_none().w(arrow_width),
        })
        .child(icon(shown, dim, cx).debug_selector(move || format!("sidebar-icon-{index}")))
}
