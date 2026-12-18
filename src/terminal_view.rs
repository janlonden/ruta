//! The view of one terminal: it paints the character cells, sends keys and pasted text to the
//! shell, selects and copies text, scrolls back, opens links and finds text in the scrollback.
//! This module is in the shell. Its children are `paint`, `blink`, `input`, `links`,
//! `mouse_events`, `search_row` and `selection`.

use alacritty_terminal::event::Event;
use alacritty_terminal::grid::Scroll;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, Hitbox, IntoElement, Pixels, Point,
    Render, Subscription, Task, Window, div, prelude::*, px,
};

use crate::actions::{ScrollPageDown, ScrollPageUp, ScrollToBottom, ScrollToTop, TERMINAL_CONTEXT};
use crate::character_cells::{self, CharacterCellSize, Side};
use crate::keys;
use crate::look;
use crate::notification_sequence::NotificationText;
use crate::pty::Pty;
use crate::shell_host::FeedEvent;
use crate::shell_program::ShellKind;
use crate::terminal_size::Size;

mod blink;
mod images;
mod input;
mod links;
mod mouse_events;
mod paint;
mod search_row;
mod selection;

pub(crate) use mouse_events::modifiers;
use paint::TerminalElement;
#[cfg(all(test, unix))]
pub(crate) use search_row::OUTPUT_PAUSE;
use search_row::ScrollbackSearch;

/// The size of a PTY whose terminal the grid doesn't show when its shell starts, and of a
/// view before its first paint. The view's first paint sets the real size.
pub(crate) const INITIAL_SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// What a terminal view tells the window it sits in.
pub(crate) enum TerminalEvent {
    /// The shell exited, so the terminal closes.
    Exited,
    /// The program asked for attention: it rang the bell, which carries no text, or sent a
    /// notification sequence with its text. A bell makes no sound and flashes nothing, and the
    /// window decides whether either gives the attention mark.
    AskedForAttention(Option<NotificationText>),
    /// The program set its title with OSC 0 or OSC 2, or reset it with `None`.
    Title(Option<String>),
    /// The shell reported a folder or the start of a command through shell integration.
    Reported,
    /// Input went to the shell, or its output arrived, which ends the rest of the window's
    /// status poll.
    InputOrOutput,
    /// A click with the link modifier on a path in the text asks to open this file in the
    /// preview, at the line that the link names after the path.
    OpenFile {
        path: std::path::PathBuf,
        position: Option<crate::position::Position>,
    },
    /// A right-click in the text asks for the context menu at `position`, in window
    /// coordinates. `selection` says whether the terminal has a selection, and `link` is the
    /// link under the pointer.
    OpenMenu {
        position: Point<Pixels>,
        selection: bool,
        link: Option<crate::menu::TextMenuLink>,
    },
}

/// One terminal's shell, its text and the selection.
pub(crate) struct TerminalView {
    pty: Pty,
    /// The kind of the shell on the PTY, which reads a quoted path its own way.
    shell_kind: ShellKind,
    focus_handle: FocusHandle,
    /// The character cell size and the terminal size from the last paint.
    character_cell: CharacterCellSize,
    size: (u16, u16),
    /// Whether the shell keeps its size while the terminal's box changes, as during a drag of
    /// the sidebar's edge, which gives the shell its new size once it ends.
    size_is_held: bool,
    /// Where a single click went down, so that dragging from there starts a selection.
    click_anchor: Option<(character_cells::Point, Side)>,
    mouse: crate::mouse::TextMouse,
    /// Present while a drag that selects is past the top or the bottom of the text.
    edge_scroll: Option<mouse_events::EdgeScroll>,
    /// Present while the link modifier is held, once the pointer has been over the text.
    held_modifier: Option<links::HeldModifier>,
    /// The path that the last check found, while the pointer stays on it.
    found_path: Option<crate::links::FoundPath>,
    /// The line under the pointer that the last search for a link read.
    link_line: links::LineBuffer,
    /// The top left corner of the text in window coordinates, from the last paint.
    text_origin: Point<Pixels>,
    /// The text's hitbox from the last paint, which tells whether the pointer is over the text.
    text_hitbox: Option<Hitbox>,
    /// Text that an input method or a dead key is composing, shown at the cursor.
    marked_text: String,
    /// The cursor's character cell in window coordinates, where an input method opens its window.
    cursor_bounds: Option<Bounds<Pixels>>,
    /// Present while the search row is open.
    search_row: Option<ScrollbackSearch>,
    /// Present while the terminal has the keyboard and its cursor blinks.
    blink: Option<blink::Blink>,
    /// GPUI's decodes of the terminal's images.
    decodes: images::Decodes,
    /// How many times the terminal's text was laid out for a paint.
    #[cfg(all(test, unix))]
    paints: usize,
    /// How many times the view learned of output that its shell printed.
    #[cfg(all(test, unix))]
    outputs: usize,
    _events: Task<()>,
    _focus: [Subscription; 2],
    _release: Subscription,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl TerminalView {
    /// A view of a shell that already runs. `events` is the receiver from `Pty::spawn`, and
    /// `shell_kind` is the kind of the shell, which reads a quoted path its own way.
    pub(crate) fn new(
        pty: Pty,
        shell_kind: ShellKind,
        mut events: UnboundedReceiver<FeedEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.spawn(async move |this, cx| {
            while let Some(first) = events.next().await {
                // The reader thread sends a wakeup per read. Handling the whole backlog in
                // one update keeps a fast producer at one redraw.
                let mut batch = vec![first];
                while let Ok(event) = events.try_recv() {
                    batch.push(event);
                }
                let output = batch.iter().any(FeedEvent::tells_of_output);
                let updated = this.update(cx, |this, cx| {
                    for event in batch {
                        this.handle_event(event, cx);
                    }
                    // A batch tells the window once, because a fast producer sends many.
                    if output {
                        cx.emit(TerminalEvent::InputOrOutput);
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        let focus_handle = cx.focus_handle();
        let focus = [
            cx.on_focus(&focus_handle, window, |this, window, cx| {
                this.show_link_at_pointer(window.modifiers(), window, cx);
                this.report_focus(true, cx);
            }),
            cx.on_blur(&focus_handle, window, |this, _, cx| {
                // The modifier's events reach only the terminal with the keyboard, so a shown
                // link would stay.
                this.hide_link(cx);
                this.report_focus(false, cx);
            }),
        ];
        TerminalView {
            pty,
            shell_kind,
            focus_handle,
            character_cell: CharacterCellSize {
                width: f32::from(INITIAL_SIZE.cell_width),
                height: f32::from(INITIAL_SIZE.cell_height),
            },
            size: (INITIAL_SIZE.columns, INITIAL_SIZE.lines),
            size_is_held: false,
            click_anchor: None,
            mouse: crate::mouse::TextMouse::default(),
            held_modifier: None,
            found_path: None,
            link_line: links::LineBuffer::default(),
            text_origin: Point::default(),
            text_hitbox: None,
            marked_text: String::new(),
            cursor_bounds: None,
            search_row: None,
            blink: None,
            decodes: images::Decodes::default(),
            #[cfg(all(test, unix))]
            paints: 0,
            #[cfg(all(test, unix))]
            outputs: 0,
            edge_scroll: None,
            _events: events,
            _focus: focus,
            // A window keeps an image's texture until it is dropped.
            _release: cx.on_release(|this: &mut TerminalView, cx| this.decodes.drop_all(cx)),
        }
    }

    /// The width of a character cell in logical pixels, from the last paint.
    #[cfg(all(test, unix))]
    pub(crate) fn character_cell_width(&self) -> f32 {
        self.character_cell.width
    }

    /// The shell's PTY, with its child pid and master file.
    pub(crate) fn pty(&self) -> &Pty {
        &self.pty
    }

    /// The kind of the shell on the PTY, which reads a quoted path its own way.
    pub(crate) fn shell_kind(&self) -> ShellKind {
        self.shell_kind
    }

    /// How many times the terminal's text was laid out for a paint. A frame that reuses the
    /// terminal's last paint doesn't count.
    #[cfg(all(test, unix))]
    pub(crate) fn paints(&self) -> usize {
        self.paints
    }

    /// How many times the view learned of output that its shell printed.
    #[cfg(all(test, unix))]
    pub(crate) fn outputs(&self) -> usize {
        self.outputs
    }

    /// The cursor's character cell in window coordinates from the last paint, or `None` while
    /// the cursor is scrolled out of view.
    #[cfg(all(test, unix))]
    pub(crate) fn cursor_bounds(&self) -> Option<Bounds<Pixels>> {
        self.cursor_bounds
    }

    /// Holds the shell's size while `held`. Once it isn't, the next paint gives the shell the
    /// size of the terminal's box.
    pub(crate) fn hold_size(&mut self, held: bool, cx: &mut Context<Self>) {
        self.size_is_held = held;
        cx.notify();
    }

    fn handle_event(&mut self, event: FeedEvent, cx: &mut Context<Self>) {
        #[cfg(all(test, unix))]
        if event.tells_of_output() {
            self.outputs += 1;
        }
        match event {
            FeedEvent::Terminal(event) => self.handle_terminal_event(event, cx),
            FeedEvent::Notification(text) => cx.emit(TerminalEvent::AskedForAttention(Some(text))),
            FeedEvent::Reported => cx.emit(TerminalEvent::Reported),
        }
    }

    fn handle_terminal_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Wakeup => {
                self.find_after_output(cx);
                self.restart_blink_after_output();
                cx.notify();
            }
            // The next render starts or stops the blink for the program's cursor.
            Event::ChildExit(_) | Event::CursorBlinkingChange => cx.notify(),
            // Only the reader thread sends this, after the shell exited and its last output
            // was read.
            Event::Exit => cx.emit(TerminalEvent::Exited),
            Event::Bell => cx.emit(TerminalEvent::AskedForAttention(None)),
            Event::Title(title) => cx.emit(TerminalEvent::Title(Some(title))),
            Event::ResetTitle => cx.emit(TerminalEvent::Title(None)),
            Event::PtyWrite(text) => self
                .pty
                .write(crate::images::with_sixel_attribute(text).into_bytes()),
            Event::ColorRequest(index, format) => {
                let rgb = look::theme(cx).for_index(index, self.pty.term().lock().colors());
                self.pty.write(format(rgb).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                self.pty.write(format(self.pty.size().into()).into_bytes());
            }
            // OSC 52 would let any program in a terminal replace what the user copied.
            Event::ClipboardStore(..)
            // OSC 52 would let any program in a terminal read what the user copied, so it
            // gets no reply.
            | Event::ClipboardLoad(..)
            // The pointer over a terminal's text is always the I-beam, also when a program
            // turns on mouse reporting, so it needs no update.
            | Event::MouseCursorDirty => {}
        }
    }

    fn report_focus(&mut self, focused: bool, cx: &mut Context<Self>) {
        let mode = *self.pty.term().lock().mode();
        if let Some(report) = keys::focus_report(focused, mode) {
            self.pty.write(report.to_vec());
        }
        cx.notify();
    }

    /// Sends input to the shell. Input clears the selection and scrolls to the bottom.
    fn send_input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        {
            let mut term = self.pty.term().lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.pty.write(bytes);
        self.restart_blink();
        cx.emit(TerminalEvent::InputOrOutput);
        cx.notify();
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_blink(window, cx);
        // The search row is inside the terminal's focus handle, so the window sees the
        // terminal take the keyboard when the row's field takes it. Its field's own keys are
        // deeper than the terminal's, so they win while it has the keyboard. The row sits on
        // the terminal's bottom edge, as the title row sits on its top edge, and the space
        // under the text stays above the row (`docs/design.md`, Look).
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(TERMINAL_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::clear_scrollback))
            .on_action(cx.listener(Self::scroll_display::<ScrollPageUp>(Scroll::PageUp)))
            .on_action(cx.listener(Self::scroll_display::<ScrollPageDown>(Scroll::PageDown)))
            .on_action(cx.listener(Self::scroll_display::<ScrollToTop>(Scroll::Top)))
            .on_action(cx.listener(Self::scroll_display::<ScrollToBottom>(Scroll::Bottom)))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                div()
                    .debug_selector(|| "terminal-text".into())
                    .flex_1()
                    .min_h_0()
                    .mb(px(look::terminal_text_insets(cx).padding_bottom))
                    .child(TerminalElement { view: cx.entity() }),
            )
            .children(self.render_search_row(window, cx))
    }
}
