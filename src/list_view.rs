//! The keys and clicks that the palette, the file search, the search in files, the context menu and
//! the confirmation share, the wheel of the first three, and the rows and the box that the file
//! search, the search in files and the context menu draw. This module is in the shell. Each of these views holds a `List` from the core, hands
//! it a `list::Key`, writes the new list back once and carries out the reply. The palette and the
//! file search also hand their list the text of their query field, and the search in files searches
//! again for it. The settings sheet takes the same keys in the same box and carries out a key
//! itself, because its answer needs the text of a row's field and the window.

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, MouseButton, ScrollDelta, ScrollEvent, SharedString, Stateful, Subscription,
    Window, div, prelude::*, px,
};
use gpui_kit::component::input::{InputEvent, InputState};

use crate::actions::{Confirm, Dismiss, PALETTE_CONTEXT, SelectNext, SelectPrevious};
use crate::colors::Theme;
use crate::config::KeyLabel;
use crate::list::{Key, List, Query, Reply, Scroll};
use crate::look::{
    self, CORNER_BUTTON_INSET, CapsOn, LIST_PADDING, NAME_FOLDER_GAP, PALETTE_WIDTH,
    QUERY_PADDING_BOTTOM, QUERY_PADDING_TOP, QUERY_PADDING_X, ROW_CORNER, ROW_GAP, ROW_HEIGHT,
    ROW_PADDING,
};
use crate::text_field;

/// A view that shows a list and takes the keys of the palette for it.
pub(crate) trait ListView: Sized + 'static {
    /// Carries out what `key` asks of the view's list, with the window, as the settings sheet
    /// opens a row's field on Enter.
    fn carry_out(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>);
}

/// A view of a list that answers each key by itself, so the view only emits what the user chose
/// from it.
pub(crate) trait ListEmitter: EventEmitter<Self::Event> + Sized + 'static {
    /// The default is only a placeholder while the list answers a key.
    type List: List + Default;
    type Event: 'static;

    fn list_mut(&mut self) -> &mut Self::List;

    /// The event that runs or opens `choice`.
    fn chosen(&self, choice: <Self::List as List>::Choice) -> Self::Event;

    /// The event that closes the list without a choice.
    fn dismissed(&self) -> Self::Event;

    /// Acts on a change of the list's query or selection, as "Choose theme" shows the selected
    /// theme.
    fn list_changed(&mut self, _cx: &mut Context<Self>) {}
}

/// A view that only emits carries out a key by handing it to its list.
impl<V: ListEmitter> ListView for V {
    fn carry_out(&mut self, key: Key, _: &mut Window, cx: &mut Context<Self>) {
        take_key(self, key, cx);
    }
}

/// Hands `key` to the view's list, keeps the list it returns, and carries out the reply.
pub(crate) fn take_key<V: ListEmitter>(view: &mut V, key: Key, cx: &mut Context<V>) {
    // The list takes the key by value, so the view lends it out and keeps the default in its
    // place for this one call. A copy would copy the file search's matches on every key, and
    // a crate that swaps in place aborts the app on a panic.
    let (list, reply) = std::mem::take(view.list_mut()).take(key);
    *view.list_mut() = list;
    match reply {
        Reply::Ignored => {}
        Reply::Changed => {
            // The key would otherwise also reach the view under the list.
            cx.stop_propagation();
            view.list_changed(cx);
            cx.notify();
        }
        Reply::Chosen(choice) => {
            let event = view.chosen(choice);
            cx.emit(event);
        }
        Reply::Dismissed => {
            let event = view.dismissed();
            cx.emit(event);
        }
    }
}

/// `element` with the keys of the palette: the commands that move the selection, run the
/// selected entry and close the list.
pub(crate) fn with_list_keys<V: ListView>(element: Div, cx: &Context<V>) -> Div {
    element
        .on_action(cx.listener(|view, _: &Confirm, window, cx| {
            view.carry_out(Key::Confirm, window, cx);
        }))
        .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
            view.carry_out(Key::Dismiss, window, cx);
        }))
        .on_action(cx.listener(|view, _: &SelectNext, window, cx| {
            view.carry_out(Key::Next, window, cx);
        }))
        .on_action(cx.listener(|view, _: &SelectPrevious, window, cx| {
            view.carry_out(Key::Previous, window, cx);
        }))
}

/// `element` that scrolls the rows of the palette, the file search or the search in files by the
/// wheel, with rows `row_height` high at the default font size. The layer that the window draws
/// under the box occludes the terminal and the preview, so the wheel over the box doesn't reach
/// them.
pub(crate) fn with_wheel<V>(element: Div, row_height: f32, cx: &Context<V>) -> Div
where
    V: ListEmitter<List: Scroll>,
{
    element.on_scroll(cx.listener(move |view, event: &ScrollEvent, _, cx| {
        // A line of a mouse wheel is one row. A trackpad gives pixels, and its small steps
        // add up in the list. GPUI's delta is positive when the wheel turns toward the top.
        let rows = match event.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -pixels.y / px(look::scaled(row_height, cx)),
        };
        // `scrolled` takes the list by value, so the view holds the default in its place
        // during this call, as in `take_key`.
        let list = std::mem::take(view.list_mut()).scrolled(rows);
        *view.list_mut() = list;
        cx.stop_propagation();
        cx.notify();
    }))
}

/// The query field of the palette, the file search or the search in files, which has the list's
/// keyboard.
pub(crate) struct QueryField {
    input: Entity<InputState>,
    _changes: Subscription,
}

impl QueryField {
    /// An empty field that shows `placeholder` and hands each change of its text to the list of
    /// the view, which ranks its entries with it.
    pub(crate) fn new<V>(
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self
    where
        V: ListEmitter<List: Query>,
    {
        Self::with_changes(
            placeholder,
            |view: &mut V, query, cx| {
                // The list lends itself out for this one call, as in `take_key`.
                let list = std::mem::take(view.list_mut()).with_query(query);
                *view.list_mut() = list;
                view.list_changed(cx);
                cx.notify();
            },
            window,
            cx,
        )
    }

    /// An empty field that shows `placeholder` and hands each change of its text to `on_change`,
    /// as the search in files does, which searches again for each query.
    pub(crate) fn with_changes<V: 'static>(
        placeholder: &'static str,
        on_change: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let input = text_field::new("", placeholder, window, cx);
        let changes = cx.subscribe(&input, move |view, input, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let query = input.read(cx).value();
            on_change(view, &query, cx);
        });
        QueryField {
            input,
            _changes: changes,
        }
    }

    /// The focus handle of the field, which is the list's keyboard.
    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    /// The element that draws the field.
    pub(crate) fn field(&self, window: &Window, cx: &mut App) -> gpui_kit::component::input::Input {
        text_field::input(&self.input, window, cx)
    }

    /// Empties the field without handing the change to the list, and shows `placeholder` in
    /// it.
    pub(crate) fn reset(&self, placeholder: &'static str, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.set_placeholder(placeholder, window, cx);
        });
    }

    /// Shows `placeholder` in the empty field, and keeps its text.
    pub(crate) fn set_placeholder(
        &self,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
    }

    /// Kit's field, which holds the text.
    #[cfg(all(test, unix))]
    pub(crate) fn input(&self) -> &Entity<InputState> {
        &self.input
    }
}

/// `row` that emits `choice` on a left press, as Enter on the row would.
pub(crate) fn chosen_on_click<V, C>(row: Stateful<Div>, choice: C, cx: &Context<V>) -> Stateful<Div>
where
    V: ListEmitter<List: List<Choice = C>>,
    C: Clone + 'static,
{
    row.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |view, _, _, cx| {
            let event = view.chosen(choice.clone());
            cx.emit(event);
        }),
    )
}

/// `row` that a left press selects through `select` and then acts on as Enter does, as a row of
/// "Choose theme", whose choice is the selection of both its lists.
pub(crate) fn confirmed_on_click<V: ListEmitter>(
    row: Stateful<Div>,
    select: impl Fn(V::List) -> V::List + 'static,
    cx: &Context<V>,
) -> Stateful<Div> {
    row.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |view, _, _, cx| {
            // The list lends itself out for this one call, as in `take_key`.
            let list = select(std::mem::take(view.list_mut()));
            *view.list_mut() = list;
            view.list_changed(cx);
            cx.notify();
            take_key(view, Key::Confirm, cx);
        }),
    )
}

/// One row of the file search or the context menu, with a faint fill when it is
/// selected or under the pointer.
pub(crate) fn row(
    id: impl Into<ElementId>,
    selected: bool,
    theme: &Theme,
    cx: &App,
) -> Stateful<Div> {
    with_fill(unselectable_row(id, cx), selected, theme)
}

/// `row` with the corner of an entry and, while it is selected, the faint fill of a selected
/// entry.
pub(crate) fn with_selected_fill(
    row: Stateful<Div>,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let fill = look::selection(theme, theme.box_background);
    row.rounded(px(ROW_CORNER))
        .when(selected, |row| row.bg(fill))
}

/// `row` that a click acts on: `with_selected_fill`, and the same fill under the pointer.
pub(crate) fn with_fill(row: Stateful<Div>, selected: bool, theme: &Theme) -> Stateful<Div> {
    let fill = look::selection(theme, theme.box_background);
    with_selected_fill(row, selected, theme)
        .cursor_pointer()
        .hover(move |row| row.bg(fill))
}

/// A row with the size and the space of `row` that can't be selected or clicked, as a heading
/// of the search in files.
pub(crate) fn unselectable_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(ROW_GAP))
        .h(px(look::scaled(ROW_HEIGHT, cx)))
        .px(px(ROW_PADDING))
}

/// A file's name in a row, cut at its end once its folder has given all its room.
pub(crate) fn name_cell(name: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(name.into())
}

/// A file's folder in dim text after its name, or nothing for a file at the root, whose name
/// then has the room up to the row's end. The folder takes only the room that the name
/// leaves, and the end of a path names the folder, so its start gives way, as in the toolbar.
pub(crate) fn folder_cell(folder: impl Into<SharedString>, theme: &Theme) -> Option<Div> {
    let folder = folder.into();
    (!folder.is_empty()).then(|| {
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .text_color(look::hsla(theme.dim))
            .child(folder)
    })
}

/// A file's name and its folder in one part of a row, `NAME_FOLDER_GAP` apart, as a row of the
/// file search and a heading of the search in files show them.
pub(crate) fn name_and_folder(name: Div, folder: Option<Div>) -> Div {
    div()
        .flex_1()
        .flex()
        .min_w_0()
        .gap(px(NAME_FOLDER_GAP))
        .child(name)
        .children(folder)
}

/// `row` with a command's label on the left and its key on the right, as the context menu shows
/// a command.
pub(crate) fn with_label_and_key(
    row: Stateful<Div>,
    label: impl IntoElement,
    key: Option<&KeyLabel>,
    cx: &App,
) -> Stateful<Div> {
    row.child(
        look::label_text(div(), cx)
            .min_w_0()
            .truncate()
            .child(label),
    )
    .children(key.map(|key| look::key_caps(key, CapsOn::Surface, cx)))
}

/// The box of the file search and the search in files: the query field with a dim
/// `count` beside it, then the rows, then dim `notes`. The box has the palette's key context.
pub(crate) fn frame(
    query: &QueryField,
    count: Option<SharedString>,
    rows: Vec<Stateful<Div>>,
    notes: impl IntoIterator<Item = SharedString>,
    theme: &Theme,
    window: &Window,
    cx: &mut App,
) -> Div {
    let count = count.map(|count| {
        div()
            .text_color(look::hsla(theme.dim))
            .child(count)
            .into_any_element()
    });
    let query_line = query_line(query, count, None, window, cx);
    frame_with(query_line, rows, notes, theme, cx)
}

/// `frame` with its `query_line` built by the caller, as "Choose theme" puts its labels
/// "Light" and "Dark" beside the query, and "Back" after them in the settings sheet's place.
pub(crate) fn frame_with(
    query_line: Div,
    rows: Vec<Stateful<Div>>,
    notes: impl IntoIterator<Item = SharedString>,
    theme: &Theme,
    cx: &mut App,
) -> Div {
    list_box(cx)
        .debug_selector(|| "list-box".into())
        .child(query_line)
        .child(rows_column(rows, notes, theme, cx))
}

/// The box of a list over the grid, as wide as the palette, with the palette's key context. Its
/// parts lie one under the other.
pub(crate) fn list_box(cx: &mut App) -> Div {
    look::box_over_grid(cx)
        .key_context(PALETTE_CONTEXT)
        .map(text_field::with_field_events)
        .w(px(look::scaled(PALETTE_WIDTH, cx)))
        .max_w_full()
        .flex()
        .flex_col()
}

/// The rows of a box one under the other, then dim `notes`.
pub(crate) fn rows_column(
    rows: Vec<Stateful<Div>>,
    notes: impl IntoIterator<Item = SharedString>,
    theme: &Theme,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .p(px(LIST_PADDING))
        .children(rows)
        .children(notes.into_iter().map(|note| note_row(note, theme, cx)))
}

/// The query field of a box over the grid, with `beside` at its right and `button` after it. A
/// button in a sheet's top right corner ends its box where the rows' text ends
/// (`docs/design.md`, Look).
pub(crate) fn query_line(
    query: &QueryField,
    beside: Option<AnyElement>,
    button: Option<AnyElement>,
    window: &Window,
    cx: &mut App,
) -> Div {
    let right = if button.is_some() {
        CORNER_BUTTON_INSET
    } else {
        QUERY_PADDING_X
    };
    div()
        .debug_selector(|| "query-line".into())
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .pl(px(QUERY_PADDING_X))
        .pr(px(right))
        .pt(px(QUERY_PADDING_TOP))
        .pb(px(QUERY_PADDING_BOTTOM))
        .child(
            // As high as a button, so a query line with a "Close" or "Back" button and one
            // without are one height, and the rows under them start at one place.
            div()
                .flex_1()
                .min_w_0()
                .h(px(look::control_height(cx)))
                .flex()
                .items_center()
                .child(
                    div()
                        .debug_selector(|| "query-field".into())
                        .flex_1()
                        .min_w_0()
                        .child(query.field(window, cx)),
                ),
        )
        .children(beside.map(|beside| div().flex_none().whitespace_nowrap().child(beside)))
        .children(button.map(|button| div().flex_none().whitespace_nowrap().child(button)))
}

/// A dim line with the height of a row in place of the rows, such as "No theme matches".
fn note_row(note: SharedString, theme: &Theme, cx: &App) -> Div {
    look::label_text(div(), cx)
        .text_color(look::hsla(theme.dim))
        .child(note)
        .h(px(look::scaled(ROW_HEIGHT, cx)))
        .px(px(ROW_PADDING))
        .flex()
        .items_center()
}
