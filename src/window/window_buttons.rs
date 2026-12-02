//! The minimize, maximize and close buttons that Ruta draws at the toolbar's right end on
//! Windows, from `docs/design.md`, section "Toolbar". This module is in the shell. Windows
//! itself handles a click on a button, because each one is a GPUI `WindowControlArea`.

use gpui::{
    AnyElement, App, Div, PathBuilder, Window, WindowControlArea, canvas, div, point, prelude::*,
    px,
};

use crate::look::{
    self, CLOSE_BUTTON_HOVER, CLOSE_BUTTON_HOVER_GLYPH, TEXT_LINE_THICKNESS, WINDOW_BUTTON_FONT,
    WINDOW_BUTTON_GLYPH_SIZE, WINDOW_BUTTON_RESTORE_OFFSET, WINDOW_BUTTON_WIDTH,
};

/// Whether the toolbar has the window buttons. macOS draws its own buttons over the toolbar,
/// and the Linux desktops draw theirs in a title bar.
pub(super) const SHOWN: bool = cfg!(windows);

/// The width the window buttons take at the toolbar's right end.
pub(super) fn width() -> f32 {
    if SHOWN { 3. * WINDOW_BUTTON_WIDTH } else { 0. }
}

/// The minimize, maximize or restore, and close buttons, from left to right.
pub(super) fn render(window: &Window, cx: &App) -> Div {
    let middle = if window.is_maximized() {
        WindowButton::Restore
    } else {
        WindowButton::Maximize
    };
    div().flex_none().h_full().flex().children(
        [WindowButton::Minimize, middle, WindowButton::Close]
            .map(|button| render_button(button, cx)),
    )
}

/// One of the window buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowButton {
    Minimize,
    Maximize,
    /// The maximize button of a maximized window.
    Restore,
    Close,
}

impl WindowButton {
    /// What Windows does on a click of the button.
    fn area(self) -> WindowControlArea {
        match self {
            WindowButton::Minimize => WindowControlArea::Min,
            WindowButton::Maximize | WindowButton::Restore => WindowControlArea::Max,
            WindowButton::Close => WindowControlArea::Close,
        }
    }

    /// The glyph of the button in `WINDOW_BUTTON_FONT`, which Windows 11 draws on its own
    /// buttons.
    fn glyph(self) -> &'static str {
        match self {
            WindowButton::Minimize => "\u{e921}",
            WindowButton::Maximize => "\u{e922}",
            WindowButton::Restore => "\u{e923}",
            WindowButton::Close => "\u{e8bb}",
        }
    }

    /// The glyph as lines, for a system without `WINDOW_BUTTON_FONT`: polylines in the square
    /// of `WINDOW_BUTTON_GLYPH_SIZE`, from its top left corner.
    fn lines(self) -> &'static [&'static [(f32, f32)]] {
        // A line of `TEXT_LINE_THICKNESS` along an edge has its middle half a line inside it,
        // so that it covers whole pixels.
        const SIZE: f32 = WINDOW_BUTTON_GLYPH_SIZE;
        const NEAR: f32 = TEXT_LINE_THICKNESS / 2.;
        const FAR: f32 = SIZE - NEAR;
        const MIDDLE: f32 = SIZE / 2. + NEAR;
        // The front square of the restore glyph, moved down, and the corner of the square
        // behind it, moved right.
        const FRONT_TOP: f32 = NEAR + WINDOW_BUTTON_RESTORE_OFFSET;
        const FRONT_RIGHT: f32 = FAR - WINDOW_BUTTON_RESTORE_OFFSET;
        const BACK_LEFT: f32 = FRONT_TOP;
        const BACK_BOTTOM: f32 = FRONT_RIGHT;
        match self {
            WindowButton::Minimize => &[&[(0., MIDDLE), (SIZE, MIDDLE)]],
            WindowButton::Maximize => &[&[
                (NEAR, NEAR),
                (FAR, NEAR),
                (FAR, FAR),
                (NEAR, FAR),
                (NEAR, NEAR),
            ]],
            WindowButton::Restore => &[
                &[
                    (NEAR, FRONT_TOP),
                    (FRONT_RIGHT, FRONT_TOP),
                    (FRONT_RIGHT, FAR),
                    (NEAR, FAR),
                    (NEAR, FRONT_TOP),
                ],
                &[
                    (BACK_LEFT, FRONT_TOP),
                    (BACK_LEFT, NEAR),
                    (FAR, NEAR),
                    (FAR, BACK_BOTTOM),
                    (FRONT_RIGHT, BACK_BOTTOM),
                ],
            ],
            WindowButton::Close => &[&[(0., 0.), (SIZE, SIZE)], &[(SIZE, 0.), (0., SIZE)]],
        }
    }
}

/// A window button as tall as the toolbar, with its glyph in the middle and a background under
/// the pointer: the red of Windows 11 for close, and the sidebar's hover elsewhere.
fn render_button(button: WindowButton, cx: &App) -> Div {
    let theme = look::theme(cx);
    let close = button == WindowButton::Close;
    let hover = if close {
        look::hsla(CLOSE_BUTTON_HOVER)
    } else {
        look::selection(theme, theme.window_background)
    };
    let glyph = if look::has_window_button_font(cx) {
        div()
            .font_family(WINDOW_BUTTON_FONT)
            .text_size(px(WINDOW_BUTTON_GLYPH_SIZE))
            .line_height(px(WINDOW_BUTTON_GLYPH_SIZE))
            .child(button.glyph())
            .into_any_element()
    } else {
        drawn_glyph(button)
    };
    div()
        .flex_none()
        .w(px(WINDOW_BUTTON_WIDTH))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(look::hsla(theme.foreground))
        .window_control_area(button.area())
        .hover(move |style| {
            let style = style.bg(hover);
            if close {
                style.text_color(look::hsla(CLOSE_BUTTON_HOVER_GLYPH))
            } else {
                style
            }
        })
        .child(glyph)
}

/// The glyph of `button` drawn as lines in the text color, which follows the hover.
fn drawn_glyph(button: WindowButton) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let color = window.text_style().color;
            let at = |(x, y): (f32, f32)| bounds.origin + point(px(x), px(y));
            for line in button.lines() {
                let mut path = PathBuilder::stroke(px(TEXT_LINE_THICKNESS));
                let mut points = line.iter().copied().map(at);
                let Some(start) = points.next() else {
                    continue;
                };
                path.move_to(start);
                points.for_each(|to| path.line_to(to));
                // A path that fails to build leaves the button blank, and a click still works.
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .size(px(WINDOW_BUTTON_GLYPH_SIZE))
    .into_any_element()
}
