//! The Toolbar at the top of the window, from `docs/design.md`, section "Toolbar". This module
//! is in the shell. It draws the sidebar button, the Palette field and the buttons at the right
//! end, measures the field's text and the buttons, and asks `toolbar::fit` where the field lies
//! and what shows.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Div, IntoElement, MouseButton, MouseDownEvent, SharedString,
    Stateful, Window, WindowControlArea, div, prelude::*, px,
};

use super::{RutaWindow, titles, window_buttons};
use crate::actions::{CommandPalette, ToggleSidebar, shown_key};
use crate::claude_notifications::{self, offer};
use crate::command::{Command, Platform};
use crate::config::KeyLabel;
use crate::kit;
use crate::look::{
    self, BAR_GAP, BOX_SPACING, BRANCH_FLOOR, Button, ButtonWeight, CapsOn, FOLDER_FLOOR, GAP,
    Icon, PADDING, PALETTE_FIELD_WIDTH, TEXT_WEIGHT,
};
use crate::status::Mark;
use crate::toolbar::{self, ButtonForm, ButtonWidths, Field, Sizes, ToolbarPress, Wanted};
use crate::updates;

/// How far the Toolbar's controls lie under the window's top edge: in the middle of the
/// Toolbar.
pub(super) fn control_top(cx: &App) -> f32 {
    (look::toolbar_height(cx) - look::control_height(cx)) / 2.
}

impl RutaWindow {
    /// The Toolbar at the top of the window: the sidebar button, the Palette field on the
    /// middle of the grid beside a sidebar of `sidebar_width`, and at the right end the
    /// Notifications button, the Update button and on Windows the window buttons. A press on
    /// it moves, maximizes or restores the window as `toolbar::press` says.
    pub(super) fn render_toolbar(
        &self,
        sidebar_width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let folder = self.focused_folder_label(cx);
        let branch = self.branch_label(cx).map(Arc::clone);
        let update_label = updates::offer(cx).map(|offer| SharedString::from(offer.button_label()));
        let palette_key = shown_key(&CommandPalette, &self.focus_handle, window);
        let sidebar_key = shown_key(&ToggleSidebar, &self.focus_handle, window);
        let key_beside_sidebar_button = sidebar_key.clone().filter(|_| self.keys_bar.is_shown());
        let offers_notifications = claude_notifications::shows_button(cx);
        let viewport = f32::from(window.viewport_size().width);
        let grid = self.grid_frame(sidebar_width, window, cx).insets();
        let window_buttons_at_left = has_window_buttons_at_left(window);
        let sizes = Sizes {
            grid_middle: (grid.left + viewport - grid.right) / 2.,
            sidebar_button_end: look::sidebar_button_end(window_buttons_at_left, cx)
                + key_beside_sidebar_button
                    .as_ref()
                    .map_or(0., |key| GAP + look::key_caps_width(key, window, cx)),
            buttons_end: viewport - window_buttons::width() - BOX_SPACING,
            field_width: look::scaled(PALETTE_FIELD_WIDTH, cx),
            spacing: BOX_SPACING,
            folder_floor: look::scaled(FOLDER_FLOOR, cx),
            branch_floor: look::scaled(BRANCH_FLOOR, cx),
            icon: look::icon_size(cx),
            gap: BAR_GAP,
            padding: PADDING,
            key_inset: look::key_caps_inset(cx),
        };
        let text_width = |text: &str| look::text_box_width(text, TEXT_WEIGHT, window, cx);
        let wanted = Wanted {
            folder: folder.as_deref().map(text_width),
            branch: branch.as_deref().map(text_width),
            key: palette_key
                .as_ref()
                .map(|key| look::key_caps_width(key, window, cx)),
            update: update_label
                .as_ref()
                .map(|label| update_buttons(label).widths(window, cx)),
            notifications: offers_notifications.then(|| notifications_button().width(window, cx)),
        };
        let fit = toolbar::fit(&wanted, &sizes);
        let top = control_top(cx);
        let shown = FieldText {
            folder,
            branch,
            key: palette_key.filter(|_| fit.field.is_some_and(|field| field.key)),
        };
        let items = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            // Windows moves the window on a drag of this area and maximizes it on a double
            // click, where the calls below do nothing. A part that takes a click stops the
            // event, and Windows leaves that click alone.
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
                    .absolute()
                    .top(px(top))
                    .left(px(look::sidebar_button_x(window_buttons_at_left, cx)))
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .child(Self::render_sidebar_button(sidebar_key, cx))
                    .when_some(key_beside_sidebar_button, |button, key| {
                        button.child(
                            look::key_caps(&key, CapsOn::Surface, cx)
                                .debug_selector(|| "sidebar-button-key".into()),
                        )
                    }),
            )
            .children(fit.field.map(|field| {
                Self::render_palette_field(field, shown, &sizes, &wanted, cx)
                    .absolute()
                    .top(px(top))
                    .left(px(field.left))
            }))
            .child(
                div()
                    .absolute()
                    .top(px(top))
                    .right(px(BOX_SPACING))
                    .flex()
                    .gap(px(BOX_SPACING))
                    .when(fit.notifications, |buttons| {
                        buttons.child(Self::render_notifications_button(cx))
                    })
                    .children(
                        update_label
                            .zip(fit.update)
                            .map(|(label, form)| Self::render_update_button(label, form, cx)),
                    ),
            );
        // The window buttons are beside the drag area and not in it, because Windows takes the
        // first control area under the pointer in the order GPUI paints them.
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

    /// The sidebar button, which shows and hides the sidebar as its `key` does. Its tooltip
    /// names the command and its key.
    fn render_sidebar_button(key: Option<KeyLabel>, cx: &mut Context<Self>) -> Stateful<Div> {
        let text: SharedString = match key {
            Some(key) => format!("{}  {}", Command::ToggleSidebar.label(), key.as_str()).into(),
            None => Command::ToggleSidebar.label().into(),
        };
        look::sidebar_button()
            .render(cx)
            .id("sidebar-button")
            .debug_selector(|| "sidebar-button".into())
            .tooltip(move |window, cx| kit::tooltip(text.clone(), window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, window, cx| {
                    // The toolbar under the button would start to move the window.
                    cx.stop_propagation();
                    window.dispatch_action(Box::new(ToggleSidebar), cx);
                }),
            )
    }

    /// The Palette field as `field` places it: the folder and the branch of `shown` in its
    /// middle and the palette's key at its right end. A click on it opens the command palette.
    fn render_palette_field(
        field: Field,
        shown: FieldText,
        sizes: &Sizes,
        wanted: &Wanted,
        cx: &mut Context<Self>,
    ) -> Div {
        let dim = look::hsla(look::theme(cx).dim);
        // `toolbar::fit` gives each text its width, and the flex layout may take a little more
        // off a text whose measured width is off by a fraction of a pixel.
        let text = |width: f32| {
            div()
                .min_w_0()
                .max_w(px(width))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(dim)
        };
        let part = |shown: Icon, text: Div| {
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(BAR_GAP))
                .child(look::parts::icon(shown, dim, cx))
                .child(text)
        };
        let side = if field.key {
            sizes.key_inset + wanted.key.unwrap_or(0.) + sizes.gap
        } else {
            sizes.padding
        };
        let FieldText {
            folder,
            branch,
            key,
        } = shown;
        let field_box = look::parts::field(cx)
            .debug_selector(|| "palette-field".into())
            .relative()
            .w(px(field.width))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(BAR_GAP))
            .px(px(side))
            .children(field.folder.zip(folder).map(|(width, folder)| {
                // The end of a path names the folder, so the start gives way.
                part(
                    Icon::Folder,
                    text(width)
                        .text_ellipsis_start()
                        .debug_selector(|| "palette-field-folder".into())
                        .child(folder),
                )
            }))
            .children(field.branch.zip(branch).map(|(width, branch)| {
                part(
                    Icon::Branch,
                    text(width)
                        .text_ellipsis()
                        .debug_selector(|| "palette-field-branch".into())
                        .child(SharedString::from(branch)),
                )
            }))
            .children(key.map(|key| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(sizes.key_inset))
                    .flex()
                    .items_center()
                    .child(
                        look::key_caps(&key, CapsOn::Surface, cx)
                            .debug_selector(|| "palette-field-key".into()),
                    )
            }));
        Self::opens_palette(field_box, cx)
    }

    /// A button at the right end of the Toolbar: `buttons` with its label or, as `form` says,
    /// with its icon and `label` in a tooltip. The caller adds what a click does, which stops
    /// the Toolbar under the button from moving the window.
    pub(super) fn render_toolbar_button(
        id: &'static str,
        label: SharedString,
        buttons: &ToolbarButtons,
        form: ButtonForm,
        cx: &App,
    ) -> Stateful<Div> {
        let shown = match form {
            ButtonForm::Label => &buttons.label,
            ButtonForm::Icon => &buttons.icon,
        };
        div()
            .id(id)
            .flex_none()
            .child(shown.render(cx).debug_selector(move || id.into()))
            .when(form == ButtonForm::Icon, |element| {
                element.tooltip(move |window, cx| kit::tooltip(label.clone(), window, cx))
            })
    }

    /// The Notifications button, which offers to turn on Claude Code's notifications in Ruta.
    /// It shows the attention mark, with its label in a tooltip. A click on it asks the palette
    /// command's question (`docs/design.md`, Claude Code's notifications).
    fn render_notifications_button(cx: &mut Context<Self>) -> impl IntoElement {
        let mark: AnyElement = titles::render_mark(Mark::Attention, look::theme(cx));
        div()
            .id("notifications-button")
            .flex_none()
            .child(
                notifications_button()
                    .render(cx)
                    .debug_selector(|| "notifications-button".into())
                    .child(mark),
            )
            .tooltip(|window, cx| kit::tooltip(offer::LABEL.into(), window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, window, cx| {
                    cx.stop_propagation();
                    claude_notifications::ask(window, cx);
                }),
            )
    }

    /// `element`, which a click opens the command palette from: the Palette field and the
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

/// The text that the Palette field may show: the focused terminal's folder, its branch, and
/// the palette's key while the field keeps it.
struct FieldText {
    folder: Option<String>,
    branch: Option<Arc<str>>,
    key: Option<KeyLabel>,
}

/// The two forms of a button at the right end of the Toolbar: with its label, and with only
/// its icon.
pub(super) struct ToolbarButtons {
    pub(super) label: Button<'static>,
    pub(super) icon: Button<'static>,
}

impl ToolbarButtons {
    /// The widths of the two forms.
    fn widths(&self, window: &Window, cx: &App) -> ButtonWidths {
        ButtonWidths {
            label: self.label.width(window, cx),
            icon: self.icon.width(window, cx),
        }
    }
}

/// The Update button, tinted with the accent, with `label` such as "Update 0.7.4"
/// (`docs/design.md`, Updates).
pub(super) fn update_buttons(label: &SharedString) -> ToolbarButtons {
    ToolbarButtons {
        label: Button::new(ButtonWeight::Tinted, label.clone()).with_icon(Icon::Get),
        icon: Button::icon_only(ButtonWeight::Tinted, Icon::Get),
    }
}

/// The Notifications button: a gray square that holds the attention mark.
fn notifications_button() -> Button<'static> {
    Button::square(ButtonWeight::Gray)
}

/// Whether the system draws the window buttons at the toolbar's left end: on macOS, out of
/// full screen.
pub(super) fn has_window_buttons_at_left(window: &Window) -> bool {
    cfg!(target_os = "macos") && !window.is_fullscreen()
}
