//! The light and dark color sets, and how the color of a character cell resolves to RGB. This
//! module is in the pure core. The defaults come from variant C of the look prototype, with grays
//! close to the ones macOS uses and its blue as the accent. The grays of the terminals and of the
//! boxes over the window come from variant AB of the borderless prototype. They are Ruta's own
//! theme, and `themes` has the others.

use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

use crate::search::InMatch;

/// The colors of one appearance, light or dark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Theme {
    /// The window, the toolbar and the sidebar.
    pub(crate) window_background: Rgb,
    /// A terminal without the focus, one step brighter than the window.
    pub(crate) unfocused_terminal_background: Rgb,
    /// The focused terminal and the preview, two steps brighter than the window.
    pub(crate) terminal_background: Rgb,
    /// The palette, the file search, the context menu, the confirmation and the problems with
    /// the config file. The rename field, the sixth box over the window, sits in a terminal's
    /// title row on the terminal's background.
    pub(crate) box_background: Rgb,
    /// Text, and the parts of a label that matter most.
    pub(crate) foreground: Rgb,
    /// Text that matters less, such as the title of a terminal without the focus.
    pub(crate) dim: Rgb,
    /// The one accent color: the mark of a running terminal, the selected text and the
    /// terminal that a dragged title would swap with.
    pub(crate) accent: Rgb,
    /// The terminal's cursor.
    pub(crate) cursor: Rgb,
    /// The 16 colors that programs name, from black to bright white.
    pub(crate) ansi: [Rgb; 16],
}

/// White: the text on the accent where it has more contrast than the window's background
/// (`docs/design.md`, Look), and the glyph of the Windows close button under the pointer.
pub(crate) const WHITE: Rgb = rgb(0x00ff_ffff);

/// The color written as `0xrrggbb`.
pub(crate) const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

// A color reads as the six digits of `#rrggbb`, the form that design tools and other themes
// use, and a separator inside it hides that form.
#[allow(clippy::unreadable_literal)]
impl Theme {
    /// The colors in dark mode.
    pub(crate) fn dark() -> Theme {
        Theme {
            window_background: rgb(0x151516),
            unfocused_terminal_background: rgb(0x1b1b1d),
            terminal_background: rgb(0x232325),
            box_background: rgb(0x2c2c2e),
            foreground: rgb(0xe6e6eb),
            dim: rgb(0x8e8e93),
            accent: rgb(0x0a84ff),
            cursor: rgb(0xe6e6eb),
            ansi: [
                rgb(0x3a3a3c),
                rgb(0xff6961),
                rgb(0x30d158),
                rgb(0xffd60a),
                rgb(0x409cff),
                rgb(0xda8fff),
                rgb(0x70d7ff),
                rgb(0xd1d1d6),
                rgb(0x636366),
                rgb(0xff8a80),
                rgb(0x5de37a),
                rgb(0xffe14d),
                rgb(0x70b5ff),
                rgb(0xe5b0ff),
                rgb(0x9be3ff),
                rgb(0xffffff),
            ],
        }
    }

    /// The colors in light mode.
    pub(crate) fn light() -> Theme {
        Theme {
            window_background: rgb(0xf5f5f7),
            unfocused_terminal_background: rgb(0xfafafc),
            terminal_background: rgb(0xffffff),
            box_background: rgb(0xffffff),
            foreground: rgb(0x1d1d1f),
            dim: rgb(0x76767b),
            accent: rgb(0x007aff),
            cursor: rgb(0x1d1d1f),
            ansi: [
                rgb(0x1d1d1f),
                rgb(0xd70015),
                rgb(0x248a3d),
                rgb(0xb25000),
                rgb(0x0040dd),
                rgb(0x8944ab),
                rgb(0x0071a4),
                rgb(0xaeaeb2),
                rgb(0x6e6e73),
                rgb(0xff3b30),
                rgb(0x34c759),
                rgb(0xff9500),
                rgb(0x007aff),
                rgb(0xaf52de),
                rgb(0x32ade6),
                rgb(0xd1d1d6),
            ],
        }
    }

    /// Resolves the color of a character cell, preferring a color the program set with an OSC
    /// sequence.
    pub(crate) fn resolve(&self, color: Color, colors: &Colors) -> Rgb {
        match color {
            Color::Spec(rgb) => rgb,
            Color::Named(name) => colors[name].unwrap_or_else(|| self.named(name)),
            Color::Indexed(index) => colors[index as usize].unwrap_or_else(|| self.indexed(index)),
        }
    }

    /// The background of a terminal that is `focused`, or of one without the focus
    /// (`docs/design.md`, Look).
    pub(crate) fn terminal(&self, focused: bool) -> Rgb {
        if focused {
            self.terminal_background
        } else {
            self.unfocused_terminal_background
        }
    }

    /// The color of text that is `dim`, such as a title without the focus, or of other text.
    pub(crate) fn text(&self, dim: bool) -> Rgb {
        if dim { self.dim } else { self.foreground }
    }

    /// The red of the 16 colors, which marks removed lines, a failed command and a problem.
    pub(crate) fn red(&self) -> Rgb {
        self.ansi[NamedColor::Red as usize]
    }

    /// The yellow of the 16 colors, which marks a terminal whose program rang the bell.
    pub(crate) fn yellow(&self) -> Rgb {
        self.ansi[NamedColor::Yellow as usize]
    }

    /// The green of the 16 colors, which marks added lines and a finished command.
    pub(crate) fn green(&self) -> Rgb {
        self.ansi[NamedColor::Green as usize]
    }

    /// The color of text on the accent, as on a filled button: white or the window's
    /// background, whichever has more contrast against the accent (`docs/design.md`, Look).
    pub(crate) fn on_accent(&self) -> Rgb {
        if contrast(WHITE, self.accent) >= contrast(self.window_background, self.accent) {
            WHITE
        } else {
            self.window_background
        }
    }

    /// The fill of a part raised from the box color, as the current segment of a switch of
    /// segments: the box color where it is brighter than the text, as in a light theme, where
    /// it is the brightest color, and otherwise the box color with `share` of the text color.
    pub(crate) fn raised(&self, share: f32) -> Rgb {
        if luminance(self.box_background) >= luminance(self.foreground) {
            self.box_background
        } else {
            mix(self.foreground, self.box_background, share)
        }
    }

    /// The brighter of the box color and the text color, which draws a switch's knob on the
    /// accent and on a gray.
    pub(crate) fn brightest(&self) -> Rgb {
        if luminance(self.box_background) >= luminance(self.foreground) {
            self.box_background
        } else {
            self.foreground
        }
    }

    /// The background of selected text on `background`: `accent_share` of the accent mixed
    /// into it.
    pub(crate) fn selected_background(&self, background: Rgb, accent_share: f32) -> Rgb {
        mix(self.accent, background, accent_share)
    }

    /// The colors that `cell` is drawn in: inverse swaps its text and background, dim dims its
    /// text, and hidden text takes the background's color. A selected character cell gets
    /// `share` of the accent mixed into its background, and a match of a search that isn't the
    /// current one gets `share` of the yellow of the 16 colors. The current match has that
    /// yellow behind text in the terminal's background, whatever the program's colors. The
    /// terminal's paint calls it for every character cell on every frame, so it returns a
    /// `Copy` value and allocates nothing.
    pub(crate) fn character_cell_colors(
        &self,
        cell: &Cell,
        colors: &Colors,
        highlight: Highlight,
        share: f32,
    ) -> CharacterCellColors {
        let (text, background) = (self.resolve(cell.fg, colors), self.resolve(cell.bg, colors));
        let (text, background) = if cell.flags.contains(Flags::INVERSE) {
            (background, text)
        } else {
            (text, background)
        };
        let text = if cell.flags.contains(Flags::DIM) {
            dim(text)
        } else {
            text
        };
        let text = if cell.flags.contains(Flags::HIDDEN) {
            background
        } else {
            text
        };
        match highlight {
            Highlight::None => CharacterCellColors { text, background },
            Highlight::Selected => CharacterCellColors {
                text,
                background: self.selected_background(background, share),
            },
            Highlight::Match => CharacterCellColors {
                text,
                background: mix(self.yellow(), background, share),
            },
            Highlight::CurrentMatch => CharacterCellColors {
                text: self.terminal_background,
                background: self.yellow(),
            },
        }
    }

    /// Answers an OSC color query, where 0 to 255 are the palette and 256 to 258 are the
    /// foreground, background and cursor.
    pub(crate) fn for_index(&self, index: usize, colors: &Colors) -> Rgb {
        colors[index].unwrap_or_else(|| match index {
            0..=255 => self.indexed(index as u8),
            257 => self.terminal_background,
            258 => self.cursor,
            _ => self.foreground,
        })
    }

    // alacritty's NamedColor numbers the ANSI colors and the dim ones, so two arms cover them.
    #[allow(clippy::wildcard_enum_match_arm)]
    fn named(&self, name: NamedColor) -> Rgb {
        match name {
            NamedColor::Foreground | NamedColor::BrightForeground => self.foreground,
            NamedColor::Background => self.terminal_background,
            NamedColor::Cursor => self.cursor,
            NamedColor::DimForeground => dim(self.foreground),
            name if (name as usize) < 16 => self.ansi[name as usize],
            // The dim colors follow DimForeground in the same order as Black to White.
            name => dim(self.ansi[name as usize - NamedColor::DimBlack as usize]),
        }
    }

    fn indexed(&self, index: u8) -> Rgb {
        match index {
            0..16 => self.ansi[index as usize],
            16..232 => {
                let steps = [0, 95, 135, 175, 215, 255];
                let cube = index - 16;
                Rgb {
                    r: steps[(cube / 36) as usize],
                    g: steps[(cube / 6 % 6) as usize],
                    b: steps[(cube % 6) as usize],
                }
            }
            232.. => {
                let level = 8 + 10 * (index - 232);
                Rgb {
                    r: level,
                    g: level,
                    b: level,
                }
            }
        }
    }
}

/// What marks a character cell beyond the colors its program gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Highlight {
    None,
    /// The character cell is part of the selected text. It wins over a match that isn't current.
    Selected,
    /// The character cell is part of a match of the search that isn't the current one.
    Match,
    /// The character cell is part of the match that the search row went to. It wins over the
    /// selection.
    CurrentMatch,
}

impl Highlight {
    /// The highlight of a character cell that the match `found` covers, if any, and that is
    /// `selected` or not.
    pub(crate) fn new(found: Option<InMatch>, selected: bool) -> Highlight {
        match (found, selected) {
            (Some(InMatch::Current), _) => Highlight::CurrentMatch,
            (_, true) => Highlight::Selected,
            (Some(InMatch::Other), false) => Highlight::Match,
            (None, false) => Highlight::None,
        }
    }
}

/// The text and background colors of one character cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CharacterCellColors {
    /// The color of the character.
    pub(crate) text: Rgb,
    /// The color behind it.
    pub(crate) background: Rgb,
}

/// `color` with each channel at two thirds of its strength.
pub(crate) fn dim(color: Rgb) -> Rgb {
    color * 0.66
}

/// The relative luminance of `color`, from 0 for black to 1 for white, as WCAG 2 counts it.
fn luminance(color: Rgb) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// The contrast ratio of two colors by WCAG 2's formula, from 1 to 21.
pub(crate) fn contrast(one: Rgb, other: Rgb) -> f32 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// `amount` of `color` over `base`, where 0 gives `base` and 1 gives `color`.
pub(crate) fn mix(color: Rgb, base: Rgb, amount: f32) -> Rgb {
    let channel = |from: u8, to: u8| {
        (f32::from(to) + (f32::from(from) - f32::from(to)) * amount).round() as u8
    };
    Rgb {
        r: channel(color.r, base.r),
        g: channel(color.g, base.g),
        b: channel(color.b, base.b),
    }
}

#[cfg(test)]
mod tests;
