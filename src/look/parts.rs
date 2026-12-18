//! The parts that the views draw with, from `docs/design.md`, section "Look": the buttons, the
//! key caps and the icons, and in `controls` the switch, the switch of segments and the stepper.
//! This module is in the shell. Each part takes its sizes from the system and its colors from the theme.

pub(crate) mod controls;

use alacritty_terminal::vte::ansi::Rgb;
use gpui::{
    App, Div, FontWeight, Hsla, ParentElement, SharedString, Styled, Svg, Window, div, prelude::*,
    px, svg,
};

use super::{CONTROL_HEIGHT, FILL_SHARE, PADDING, hsla, label_text, label_width, scaled, theme};
use crate::colors::mix;
use crate::config::KeyLabel;

/// The side of an icon at the default font size.
const ICON_SIZE: f32 = 16.;
/// The corner of a control: a button, the switch of segments and the stepper.
pub(crate) const CONTROL_CORNER: f32 = 8.;
/// The space between a button's edge and its label: text sits one inset from an edge.
const BUTTON_PADDING_X: f32 = PADDING;
/// The space between a button's edge and its icon when the icon comes first.
const BUTTON_ICON_INSET: f32 = 8.;
/// The space between an icon, a label and key caps in a button.
const BUTTON_GAP: f32 = 8.;
/// The weight of a filled button's label.
const FILLED_LABEL_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// How much of the text color a gray control has under the pointer, and the switch while it
/// is off.
const STRONG_FILL_SHARE: f32 = 0.11;
/// How much of the accent a tinted button has (`docs/design.md`, Look).
const TINT_SHARE: f32 = 0.14;
/// How much of the text color a filled button's accent takes under the pointer.
const FILLED_HOVER_SHARE: f32 = 0.12;

/// The height and the least width of a key cap at the default font size.
const KEY_CAP_SIZE: f32 = 18.;
/// The space between a key cap's left or right edge and its text.
const KEY_CAP_PADDING_X: f32 = 4.;
/// The corner of a key cap.
const KEY_CAP_CORNER: f32 = 4.;
/// The corner of a theme's swatch, which is about as small as a key cap.
const SWATCH_CORNER: f32 = KEY_CAP_CORNER;
/// The space between two key caps.
const KEY_CAP_GAP: f32 = 2.;
/// The size of a key cap's text, as a multiple of the font size.
const KEY_CAP_TEXT_SCALE: f32 = 11. / 12.;
/// The weight of a key cap's text.
const KEY_CAP_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// How much of the text on the accent a key cap on a filled button has.
const KEY_CAP_ON_ACCENT_SHARE: f32 = 0.18;

/// An icon of the program, a line drawing on 16 by 16 (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(all(test, unix)),
    expect(
        dead_code,
        reason = "the later tickets of the omni spec draw the others"
    )
)]
pub(crate) enum Icon {
    Search,
    Sidebar,
    Beside,
    Over,
    Close,
    Sliders,
    File,
    Folder,
    Branch,
    Right,
    Down,
    Left,
    UpDown,
    Copy,
    Open,
    Split,
    Minus,
    Plus,
    Get,
    Check,
}

impl Icon {
    /// Every icon.
    #[cfg(all(test, unix))]
    pub(crate) const ALL: [Icon; 20] = [
        Icon::Search,
        Icon::Sidebar,
        Icon::Beside,
        Icon::Over,
        Icon::Close,
        Icon::Sliders,
        Icon::File,
        Icon::Folder,
        Icon::Branch,
        Icon::Right,
        Icon::Down,
        Icon::Left,
        Icon::UpDown,
        Icon::Copy,
        Icon::Open,
        Icon::Split,
        Icon::Minus,
        Icon::Plus,
        Icon::Get,
        Icon::Check,
    ];

    /// The SVG file of the icon, which ships inside the program. GPUI draws only its shape, in
    /// the color of the element.
    fn svg(self) -> &'static [u8] {
        match self {
            Icon::Search => include_bytes!("icons/search.svg"),
            Icon::Sidebar => include_bytes!("icons/sidebar.svg"),
            Icon::Beside => include_bytes!("icons/beside.svg"),
            Icon::Over => include_bytes!("icons/over.svg"),
            Icon::Close => include_bytes!("icons/close.svg"),
            Icon::Sliders => include_bytes!("icons/sliders.svg"),
            Icon::File => include_bytes!("icons/file.svg"),
            Icon::Folder => include_bytes!("icons/folder.svg"),
            Icon::Branch => include_bytes!("icons/branch.svg"),
            Icon::Right => include_bytes!("icons/right.svg"),
            Icon::Down => include_bytes!("icons/down.svg"),
            Icon::Left => include_bytes!("icons/left.svg"),
            Icon::UpDown => include_bytes!("icons/up-down.svg"),
            Icon::Copy => include_bytes!("icons/copy.svg"),
            Icon::Open => include_bytes!("icons/open.svg"),
            Icon::Split => include_bytes!("icons/split.svg"),
            Icon::Minus => include_bytes!("icons/minus.svg"),
            Icon::Plus => include_bytes!("icons/plus.svg"),
            Icon::Get => include_bytes!("icons/get.svg"),
            Icon::Check => include_bytes!("icons/check.svg"),
        }
    }
}

/// The side of an icon.
pub(crate) fn icon_size(cx: &App) -> f32 {
    scaled(ICON_SIZE, cx)
}

/// `icon` in `color`. Ruta registers no asset source, so GPUI draws the icon from the bytes
/// (`docs/facts.md`, GPUI).
pub(crate) fn icon(icon: Icon, color: Hsla, cx: &App) -> Svg {
    svg()
        .data(icon.svg())
        .flex_none()
        .size(px(icon_size(cx)))
        .text_color(color)
}

/// The height of a control: a button, the switch of segments and a sidebar entry.
pub(crate) fn control_height(cx: &App) -> f32 {
    scaled(CONTROL_HEIGHT, cx)
}

/// How far the box of a button without a fill hangs outside the padding: half of what a
/// control is higher than its icon, and at most the padding, so the box never passes the bar's
/// edge (`docs/design.md`, Look).
fn plain_button_hang(cx: &App) -> f32 {
    ((control_height(cx) - icon_size(cx)) / 2.).min(PADDING)
}

/// The space between a bar's edge and a button without a fill at its end, so its icon ends one
/// padding from the edge, where text would (`docs/design.md`, Look).
pub(crate) fn plain_button_inset(cx: &App) -> f32 {
    PADDING - plain_button_hang(cx)
}

/// `share` of the text color over whatever lies under it: the fill of a gray control.
fn fill(share: f32, cx: &App) -> Hsla {
    hsla(theme(cx).foreground).opacity(share)
}

/// The box of a field a control high, which a click opens something from: a gray control's
/// fill, its stronger fill under the pointer, and its corner. The caller adds its width and
/// what it shows, as the Palette field does.
pub(crate) fn field(cx: &App) -> Div {
    let hover = fill(STRONG_FILL_SHARE, cx);
    typing_field(cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}

/// The box of a field a control high that takes typed text, as the query of the Command
/// palette: a gray control's fill and its corner.
pub(crate) fn typing_field(cx: &App) -> Div {
    div()
        .flex_none()
        .h(px(control_height(cx)))
        .rounded(px(CONTROL_CORNER))
        .bg(fill(FILL_SHARE, cx))
}

/// The four weights of a button (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonWeight {
    /// Filled with the accent, for the one main action of a place.
    Filled,
    /// Tinted with the accent.
    Tinted,
    /// A gray fill.
    Gray,
    /// No fill until the pointer is over it.
    Plain,
}

/// A button a control high: an icon, a label and key caps, each of which it may lack. A button
/// with only an icon is square, except a button without a fill above font size 24.
#[derive(Clone, Debug)]
pub(crate) struct Button<'a> {
    pub(crate) weight: ButtonWeight,
    pub(crate) icon: Option<Icon>,
    pub(crate) label: Option<SharedString>,
    pub(crate) key: Option<&'a KeyLabel>,
}

impl<'a> Button<'a> {
    /// A button of `weight` with `label`.
    pub(crate) fn new(weight: ButtonWeight, label: impl Into<SharedString>) -> Self {
        Button {
            weight,
            icon: None,
            label: Some(label.into()),
            key: None,
        }
    }

    /// A square button of `weight` with only `icon`, which a tooltip names.
    pub(crate) fn icon_only(weight: ButtonWeight, icon: Icon) -> Self {
        Button {
            weight,
            icon: Some(icon),
            label: None,
            key: None,
        }
    }

    /// A square button of `weight` with nothing in it. The caller adds what it shows, as the
    /// Notifications button adds the attention mark.
    pub(crate) fn square(weight: ButtonWeight) -> Self {
        Button {
            weight,
            icon: None,
            label: None,
            key: None,
        }
    }

    /// The button with `icon` before its label.
    #[must_use]
    pub(crate) fn with_icon(self, icon: Icon) -> Self {
        Button {
            icon: Some(icon),
            ..self
        }
    }

    /// The button with `key` as key caps after its label, or without key caps.
    #[must_use]
    pub(crate) fn with_key(self, key: Option<&'a KeyLabel>) -> Self {
        Button { key, ..self }
    }

    /// Whether the button shows only its icon.
    fn is_square(&self) -> bool {
        self.label.is_none() && self.key.is_none()
    }

    /// The space at the button's left and right ends. An icon that comes first sits closer to
    /// the edge, and the key caps sit as far from the right edge as from the top and bottom.
    fn padding(&self, cx: &App) -> (f32, f32) {
        let left = if self.icon.is_some() {
            BUTTON_ICON_INSET
        } else {
            BUTTON_PADDING_X
        };
        let right = if self.key.is_some() {
            key_caps_inset(cx)
        } else {
            BUTTON_PADDING_X
        };
        (left, right)
    }

    /// The width of a button with only its icon: a control's height, except that a button
    /// without a fill hangs at most the padding past its icon at each side, so above font size
    /// 24 it is narrower than it is high.
    pub(crate) fn icon_only_width(&self, cx: &App) -> f32 {
        match self.weight {
            ButtonWeight::Plain => icon_size(cx) + 2. * plain_button_hang(cx),
            ButtonWeight::Filled | ButtonWeight::Tinted | ButtonWeight::Gray => control_height(cx),
        }
    }

    /// The width that `render` draws the button at.
    pub(crate) fn width(&self, window: &Window, cx: &App) -> f32 {
        if self.is_square() {
            return self.icon_only_width(cx);
        }
        let (left, right) = self.padding(cx);
        let parts = [
            self.icon.map(|_| icon_size(cx)),
            self.label
                .as_ref()
                .map(|label| label_width(label, self.label_weight(), window, cx).ceil()),
            self.key.map(|key| key_caps_width(key, window, cx)),
        ];
        let (count, width) = parts
            .into_iter()
            .flatten()
            .fold((0_usize, 0.), |(count, sum), width| {
                (count + 1, sum + width)
            });
        left + width + BUTTON_GAP * count.saturating_sub(1) as f32 + right
    }

    /// The weight of the label's text.
    fn label_weight(&self) -> FontWeight {
        match self.weight {
            ButtonWeight::Filled => FILLED_LABEL_WEIGHT,
            ButtonWeight::Tinted | ButtonWeight::Gray | ButtonWeight::Plain => FontWeight::NORMAL,
        }
    }

    /// The button. The caller adds what a click does.
    pub(crate) fn render(&self, cx: &App) -> Div {
        let theme = theme(cx);
        let (background, color, hover) = match self.weight {
            ButtonWeight::Filled => {
                let accent = hsla(theme.accent);
                let hover = hsla(mix(theme.foreground, theme.accent, FILLED_HOVER_SHARE));
                (accent, hsla(theme.on_accent()), hover)
            }
            ButtonWeight::Tinted => {
                let tint = hsla(theme.accent).opacity(TINT_SHARE);
                (tint, hsla(theme.accent), tint)
            }
            ButtonWeight::Gray => (
                fill(FILL_SHARE, cx),
                hsla(theme.foreground),
                fill(STRONG_FILL_SHARE, cx),
            ),
            ButtonWeight::Plain => (
                Hsla::transparent_black(),
                hsla(theme.dim),
                fill(FILL_SHARE, cx),
            ),
        };
        let caps_on = match self.weight {
            ButtonWeight::Filled => CapsOn::Accent,
            ButtonWeight::Tinted | ButtonWeight::Gray | ButtonWeight::Plain => CapsOn::Surface,
        };
        let size = px(control_height(cx));
        let (left, right) = self.padding(cx);
        let foreground = hsla(theme.foreground);
        let is_plain = self.weight == ButtonWeight::Plain;
        label_text(div(), cx)
            .flex_none()
            .flex()
            .items_center()
            .h(size)
            .gap(px(BUTTON_GAP))
            .rounded(px(CONTROL_CORNER))
            .cursor_pointer()
            .bg(background)
            .text_color(color)
            .font_weight(self.label_weight())
            .hover(move |style| {
                let style = style.bg(hover);
                if is_plain {
                    style.text_color(foreground)
                } else {
                    style
                }
            })
            .map(|button| {
                if self.is_square() {
                    button.w(px(self.icon_only_width(cx))).justify_center()
                } else {
                    button.pl(px(left)).pr(px(right))
                }
            })
            .children(self.icon.map(|shown| icon(shown, color, cx)))
            .children(self.label.clone())
            .children(self.key.map(|key| key_caps(key, caps_on, cx)))
    }
}

/// What key caps sit on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CapsOn {
    /// A row, a box, a bar or a button other than a filled one.
    Surface,
    /// A filled button's accent.
    Accent,
}

/// The height and the least width of a key cap.
fn key_cap_size(cx: &App) -> f32 {
    scaled(KEY_CAP_SIZE, cx)
}

/// The space between key caps at the end of a control and the control's end: as much as
/// above and below them.
pub(crate) fn key_caps_inset(cx: &App) -> f32 {
    (control_height(cx) - key_cap_size(cx)) / 2.
}

/// The size of a key cap's text.
fn key_cap_text_size(cx: &App) -> f32 {
    super::font_size(cx) * KEY_CAP_TEXT_SCALE
}

/// `label` as key caps: one cap per modifier and one for the key (`docs/design.md`, Look).
pub(crate) fn key_caps(label: &KeyLabel, on: CapsOn, cx: &App) -> Div {
    let theme = theme(cx);
    let (background, color) = match on {
        CapsOn::Surface => (fill(FILL_SHARE, cx), hsla(theme.dim)),
        CapsOn::Accent => {
            let text = hsla(theme.on_accent());
            (text.opacity(KEY_CAP_ON_ACCENT_SHARE), text)
        }
    };
    let size = px(key_cap_size(cx));
    let text_size = px(key_cap_text_size(cx));
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(KEY_CAP_GAP))
        .children(label.caps().map(|cap| {
            label_text(div(), cx)
                .flex()
                .items_center()
                .justify_center()
                .h(size)
                .min_w(size)
                .px(px(KEY_CAP_PADDING_X))
                .rounded(px(KEY_CAP_CORNER))
                .bg(background)
                .text_color(color)
                .text_size(text_size)
                .font_weight(KEY_CAP_WEIGHT)
                .child(SharedString::from(cap.to_owned()))
        }))
}

/// A theme's swatch, as large as an icon: a stripe of each of `colors`, from the left.
pub(crate) fn swatch(colors: [Rgb; 3], cx: &App) -> Div {
    let [first, middle, last] = colors.map(|color| div().flex_1().h_full().bg(hsla(color)));
    // GPUI clips a child to a rectangle and not to its parent's corners, so the outer stripes
    // round their own.
    div()
        .flex_none()
        .flex()
        .size(px(icon_size(cx)))
        .child(first.rounded_l(px(SWATCH_CORNER)))
        .child(middle)
        .child(last.rounded_r(px(SWATCH_CORNER)))
}

/// The width of what `key_caps` draws for `label`.
pub(crate) fn key_caps_width(label: &KeyLabel, window: &Window, cx: &App) -> f32 {
    let size = key_cap_size(cx);
    let text_size = key_cap_text_size(cx);
    let (count, width) = label.caps().fold((0_usize, 0.), |(count, sum), cap| {
        let text = super::text_width_in(cap, &super::label_font(KEY_CAP_WEIGHT), text_size, window);
        let cap_width = (text.ceil() + 2. * KEY_CAP_PADDING_X).max(size);
        (count + 1, sum + cap_width)
    });
    width + KEY_CAP_GAP * count.saturating_sub(1) as f32
}
