//! The toolbar at the top of the window, from `docs/design.md`, section "Toolbar". This
//! module is in the shell. It measures the text of the toolbar's items, asks `toolbar::fit`
//! which of them show and how wide, and draws them.

use std::sync::Arc;

use gpui::{
    App, Context, Div, FocusHandle, IntoElement, MouseButton, MouseDownEvent, SharedString,
    Stateful, Window, WindowControlArea, div, prelude::*, px,
};

use super::{RutaWindow, window_buttons};
use crate::actions::{CommandPalette, shown_key};
use crate::claude_notifications::{self, offer};
use crate::command::Platform;
use crate::kit;
use crate::look::{
    self, BAR_ITEM_GAP, BAR_PART_PADDING, BRANCH_FLOOR, Button, ButtonWeight, FOLDER_FLOOR, Icon,
    NOTIFICATIONS_PILL_ICON, TEXT_WEIGHT, TOOLBAR_END_INSET, TOOLBAR_INSET, TOOLBAR_INSET_MACOS,
    TOOLBAR_TEXT_END,
};
use crate::toolbar::{self, Commands, Fit, Pill, PillWidths, Sizes, ToolbarPress, Wanted};
use crate::updates;

impl RutaWindow {
    /// The toolbar at the top of the window: the focused terminal's folder in the middle, which
    /// may reach over the sidebar of `sidebar_width`, and at the right end the update pill, the
    /// notifications pill and on Windows the window buttons. A press on it moves, maximizes or
    /// restores the window as `toolbar::press` says.
    pub(super) fn render_toolbar(
        &self,
        sidebar_width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let dim = look::hsla(look::theme(cx).dim);
        let sidebar_shown = self.sidebar_state(cx).shown;
        let inset = inset(window);
        // Over the sidebar the middle may reach until its folder starts at the inset.
        let reach_start = inset - BAR_PART_PADDING;
        let left_width = if sidebar_shown {
            sidebar_width.max(reach_start)
        } else {
            inset
        };
        let folder = self.focused_folder_label(cx);
        let branch = self.branch_label(cx).map(Arc::clone);
        let update_label = updates::offer(cx).map(|offer| SharedString::from(offer.pill_label()));
        let room = f32::from(window.viewport_size().width) - left_width;
        let over_sidebar = sidebar_shown.then_some(left_width - reach_start);
        let fit = measured_fit(
            Shown {
                folder: folder.as_deref(),
                branch: branch.as_deref(),
                update_label: update_label.as_ref(),
                offers_claude_notifications: claude_notifications::shows_pill(cx),
            },
            room,
            over_sidebar,
            &self.focus_handle,
            window,
            cx,
        );
        // The folder and the branch look alike (`docs/design.md`, Toolbar). `toolbar::fit`
        // gives each its width, and the flex layout may take a little more off a label whose
        // measured width is off by a fraction of a pixel.
        let dim_label = |width: f32| {
            div()
                .min_w_0()
                .max_w(px(width))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(dim)
        };
        let items = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden()
            // Windows moves the window on a drag of this area and maximizes it on a double
            // click, where the calls below do nothing. An item that takes a click stops
            // the event, and Windows leaves that click alone.
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                match toolbar::press(Platform::current(), event.click_count) {
                    ToolbarPress::MoveWindow => window.start_window_move(),
                    ToolbarPress::TitleBarDoubleClick => window.titlebar_double_click(),
                    ToolbarPress::ZoomWindow => window.zoom_window(),
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(px(left_width - fit.over_sidebar.unwrap_or(0.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .map(|middle| match fit.over_sidebar {
                        Some(_) => middle.justify_start(),
                        None => middle.justify_center(),
                    })
                    .gap(px(BAR_ITEM_GAP))
                    .px(px(BAR_PART_PADDING))
                    .children(fit.folder.zip(folder).map(|(width, folder)| {
                        // The end of a path names the folder, so the start gives way.
                        dim_label(width)
                            .text_ellipsis_start()
                            .debug_selector(|| "toolbar-folder".into())
                            .child(folder)
                    }))
                    .children(fit.branch.zip(branch).map(|(width, branch)| {
                        dim_label(width)
                            .text_ellipsis()
                            .debug_selector(|| "toolbar-branch".into())
                            .child(SharedString::from(branch))
                    }))
                    .children(self.render_commands_label(fit.commands, window, cx)),
            )
            .when(!fit.shows_pill(), |items| items.pr(px(TOOLBAR_TEXT_END)))
            .when(fit.shows_pill(), |items| {
                items.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(BAR_ITEM_GAP))
                        .pl(px(BAR_PART_PADDING))
                        .mr(px(TOOLBAR_END_INSET))
                        .children(
                            update_label
                                .zip(fit.update)
                                .map(|(label, pill)| Self::render_update_pill(label, pill, cx)),
                        )
                        .children(
                            fit.claude_notifications
                                .map(|pill| Self::render_claude_notifications_pill(pill, cx)),
                        ),
                )
            });
        // The buttons are beside the drag area and not in it, because Windows takes the first
        // control area under the pointer in the order GPUI paints them.
        div()
            .debug_selector(|| "toolbar".into())
            .flex_none()
            .h(px(look::toolbar_height(cx)))
            .flex()
            .overflow_hidden()
            .child(items)
            .when(window_buttons::SHOWN, |toolbar| {
                toolbar.child(window_buttons::render(window, cx))
            })
    }

    /// The "Commands" label of the toolbar, with the palette's key while `commands` keeps it.
    /// A click on it opens the command palette.
    fn render_commands_label(
        &self,
        commands: Commands,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let key = match commands {
            Commands::WithKey => shown_key(&CommandPalette, &self.focus_handle, window),
            Commands::WithoutKey => None,
            Commands::Hidden => return None,
        };
        let label = look::action_label("Commands", key.as_ref(), look::theme(cx), cx)
            .debug_selector(|| "commands-label".into());
        Some(Self::opens_palette(label, cx))
    }

    /// A button at the right end of the toolbar: `buttons` with its label or, as `pill` says,
    /// with its icon and `label` in a tooltip. The caller adds what a click does, which stops
    /// the toolbar under the button from moving the window.
    pub(super) fn render_pill(
        id: &'static str,
        label: SharedString,
        buttons: &PillButtons,
        pill: Pill,
        cx: &App,
    ) -> Stateful<Div> {
        let shown = match pill {
            Pill::Label => &buttons.label,
            Pill::Icon => &buttons.icon,
        };
        div()
            .id(id)
            .flex_none()
            .child(shown.render(cx).debug_selector(move || id.into()))
            .when(pill == Pill::Icon, |element| {
                element.tooltip(move |window, cx| kit::tooltip(label.clone(), window, cx))
            })
    }

    /// The notifications pill, which offers to turn on Claude Code's notifications in Ruta. A
    /// click on it asks the palette command's question (`docs/design.md`, Claude Code's
    /// notifications).
    fn render_claude_notifications_pill(pill: Pill, cx: &mut Context<Self>) -> impl IntoElement {
        Self::render_pill(
            "notifications-pill",
            offer::LABEL.into(),
            &notifications_buttons(),
            pill,
            cx,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, window, cx| {
                cx.stop_propagation();
                claude_notifications::ask(window, cx);
            }),
        )
    }

    /// `element`, which a click opens the command palette from: the "Commands" label and the
    /// "+N" entry of the Shelf.
    pub(super) fn opens_palette(element: Div, cx: &mut Context<Self>) -> Div {
        element.on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, window, cx| {
                // The toolbar under the element would start to move the window.
                cx.stop_propagation();
                window.dispatch_action(Box::new(CommandPalette), cx);
            }),
        )
    }
}

/// The two forms of a button at the right end of the toolbar: with its label, and with only
/// its icon.
pub(super) struct PillButtons {
    pub(super) label: Button<'static>,
    pub(super) icon: Button<'static>,
}

impl PillButtons {
    /// The widths of the two forms.
    fn widths(&self, window: &Window, cx: &App) -> PillWidths {
        PillWidths {
            label: self.label.width(window, cx),
            icon: self.icon.width(window, cx),
        }
    }
}

/// The update button, tinted with the accent, with `label` such as "Update 0.7.4"
/// (`docs/design.md`, Updates).
pub(super) fn update_buttons(label: &SharedString) -> PillButtons {
    PillButtons {
        label: Button::new(ButtonWeight::Tinted, label.clone()).with_icon(Icon::Get),
        icon: Button::icon_only(ButtonWeight::Tinted, Icon::Get),
    }
}

/// The notifications button, gray, which shows the dot of the attention mark in place of its
/// label.
fn notifications_buttons() -> PillButtons {
    PillButtons {
        label: Button::new(ButtonWeight::Gray, offer::LABEL),
        icon: Button::new(ButtonWeight::Gray, NOTIFICATIONS_PILL_ICON),
    }
}

/// Whether the system draws the window buttons at the toolbar's left end: on macOS, out of
/// full screen.
pub(super) fn has_window_buttons_at_left(window: &Window) -> bool {
    cfg!(target_os = "macos") && !window.is_fullscreen()
}

/// Where the toolbar's content starts from the window's left edge: after the window buttons
/// on macOS, which full screen hides.
pub(super) fn inset(window: &Window) -> f32 {
    if has_window_buttons_at_left(window) {
        TOOLBAR_INSET_MACOS
    } else {
        TOOLBAR_INSET
    }
}

/// The toolbar's items that may show.
#[derive(Clone, Copy)]
struct Shown<'a> {
    folder: Option<&'a str>,
    branch: Option<&'a str>,
    update_label: Option<&'a SharedString>,
    offers_claude_notifications: bool,
}

/// What the toolbar shows of `shown` in `room`, the width right of the sidebar, and
/// `over_sidebar`, the width over the sidebar that the middle may take or `None` while the
/// sidebar hides, from the measured widths of its items, with the keys that bind in the
/// element of `within`.
fn measured_fit(
    shown: Shown,
    room: f32,
    over_sidebar: Option<f32>,
    within: &FocusHandle,
    window: &Window,
    cx: &Context<RutaWindow>,
) -> Fit {
    let Shown {
        folder,
        branch,
        update_label,
        offers_claude_notifications,
    } = shown;
    let width = |text: &str| look::text_box_width(text, TEXT_WEIGHT, window, cx);
    let key_width =
        |key: Option<crate::config::KeyLabel>| look::key_width(key.as_ref(), window, cx);
    let wanted = Wanted {
        folder: folder.map(width),
        branch: branch.map(width),
        commands: width("Commands"),
        commands_key: key_width(shown_key(&CommandPalette, within, window)),
        update: update_label.map(|label| update_buttons(label).widths(window, cx)),
        claude_notifications: offers_claude_notifications
            .then(|| notifications_buttons().widths(window, cx)),
    };
    let sizes = Sizes {
        room,
        over_sidebar,
        window_buttons: window_buttons::width(),
        folder_floor: look::scaled(FOLDER_FLOOR, cx),
        branch_floor: look::scaled(BRANCH_FLOOR, cx),
        gap: BAR_ITEM_GAP,
        middle_padding: 2. * BAR_PART_PADDING,
        pill_gap: BAR_ITEM_GAP,
        pills_start: BAR_PART_PADDING,
        pills_end: TOOLBAR_END_INSET,
        text_end: TOOLBAR_TEXT_END,
    };
    toolbar::fit(&wanted, &sizes)
}
