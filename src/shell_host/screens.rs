//! The escape sequences that rebuild the shell host's terminal of a shell in a new terminal:
//! the scrollback, the screens, the cursor, the modes, the colors and the title, as tmux
//! sends on attach (ADR 0009). This module is in the pure core.

use std::fmt::{Display, Write};

use alacritty_terminal::grid::{Cursor, Dimensions, Grid, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::color::{COUNT, Colors};
use alacritty_terminal::vte::ansi::{Color, CursorShape, CursorStyle, NamedColor, Rgb};

use crate::cursor;
use crate::images;

/// What a window that connects rebuilds of the shell host's terminal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Screens<'a> {
    /// The normal screen and its scrollback.
    pub(crate) primary: &'a Grid<Cell>,
    /// The alternate screen, while a program shows it.
    pub(crate) alternate: Option<Alternate<'a>>,
    /// The modes of the screen that shows.
    pub(crate) mode: TermMode,
    /// The colors that programs set, as `colors_of` gives them.
    pub(crate) colors: [Option<Rgb>; COUNT],
    pub(crate) cursor_style: CursorStyle,
    /// The title that a program set.
    pub(crate) title: Option<&'a str>,
}

/// The alternate screen that a program shows, and the Kitty keyboard flags of the normal screen
/// under it, which alacritty keeps apart from the alternate screen's and sets again at the swap
/// back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Alternate<'a> {
    pub(crate) grid: &'a Grid<Cell>,
    pub(crate) primary_keyboard: TermMode,
}

/// The modes that a private mode sequence (`CSI ? <number> h`) sets, with their numbers.
const PRIVATE_MODES: [(TermMode, u16); 13] = [
    (TermMode::APP_CURSOR, 1),
    (TermMode::ORIGIN, 6),
    (TermMode::LINE_WRAP, 7),
    (TermMode::SHOW_CURSOR, 25),
    (TermMode::MOUSE_REPORT_CLICK, 1000),
    (TermMode::MOUSE_DRAG, 1002),
    (TermMode::MOUSE_MOTION, 1003),
    (TermMode::FOCUS_IN_OUT, 1004),
    (TermMode::UTF8_MOUSE, 1005),
    (TermMode::SGR_MOUSE, 1006),
    (TermMode::ALTERNATE_SCROLL, 1007),
    (TermMode::URGENCY_HINTS, 1042),
    (TermMode::BRACKETED_PASTE, 2004),
];

/// The flags that a select graphic rendition sequence (`CSI <codes> m`) sets, with their
/// codes.
const STYLES: [(Flags, &str); 11] = [
    (Flags::BOLD, "1"),
    (Flags::DIM, "2"),
    (Flags::ITALIC, "3"),
    (Flags::UNDERLINE, "4"),
    (Flags::DOUBLE_UNDERLINE, "4:2"),
    (Flags::UNDERCURL, "4:3"),
    (Flags::DOTTED_UNDERLINE, "4:4"),
    (Flags::DASHED_UNDERLINE, "4:5"),
    (Flags::INVERSE, "7"),
    (Flags::HIDDEN, "8"),
    (Flags::STRIKEOUT, "9"),
];

/// The flags of a cell that its place on the line gives it, which writing the line again
/// gives it too.
const LAYOUT: Flags = Flags::WRAPLINE
    .union(Flags::WIDE_CHAR)
    .union(Flags::WIDE_CHAR_SPACER)
    .union(Flags::LEADING_WIDE_CHAR_SPACER);

/// The Kitty keyboard flags of `mode` as the protocol numbers them.
#[must_use]
pub(crate) fn keyboard_flags(mode: TermMode) -> u32 {
    (mode & TermMode::KITTY_KEYBOARD_PROTOCOL).bits()
        >> TermMode::DISAMBIGUATE_ESC_CODES.bits().trailing_zeros()
}

/// The colors of `colors`, which alacritty's `Colors` keeps in a type that can't be compared
/// or printed.
#[must_use]
pub(crate) fn colors_of(colors: &Colors) -> [Option<Rgb>; COUNT] {
    std::array::from_fn(|index| colors[index])
}

impl Screens<'_> {
    /// The escape sequences that make a new terminal of the same size show what these screens
    /// show, in the same modes, and write later output as these would.
    #[must_use]
    pub(crate) fn rebuild(&self) -> Vec<u8> {
        let writer = Writer {
            marks: Marks::Kept,
            ..Writer::default()
        };
        let writer = writer.title(self.title).colors(&self.colors);
        let writer = writer.lines(self.primary);
        let writer = match self.alternate {
            Some(Alternate {
                grid,
                primary_keyboard,
            }) => writer
                .cursor(&self.primary.cursor, self.primary)
                .keyboard(primary_keyboard)
                .text("\x1b[?1049h\x1b[H")
                .lines(grid)
                .modes(self.mode)
                .saved_cursor(&grid.saved_cursor)
                .cursor(&grid.cursor, grid),
            None => writer
                .modes(self.mode)
                .saved_cursor(&self.primary.saved_cursor)
                .cursor(&self.primary.cursor, self.primary),
        };
        writer
            .last_modes(self.mode)
            .cursor_style(self.cursor_style)
            .out
            .into_bytes()
    }
}

impl Screens<'_> {
    /// The lines of the scrollback and the screen with their colors and styles, and after them
    /// those of the alternate screen while a program shows it, as a launch after a restart
    /// shows them above a new shell (`docs/design.md`, Windows and quitting). They hold no
    /// modes, no cursor, no title and no image, end on the last line that isn't empty, and
    /// leave the theme's style and no link for what follows.
    #[must_use]
    pub(crate) fn text(&self) -> Vec<u8> {
        let primary = last_filled_line(self.primary);
        let writer = match primary {
            Some(last) => Writer::default().lines_through(self.primary, last),
            None => Writer::default(),
        };
        let alternate = self
            .alternate
            .as_ref()
            .and_then(|alternate| Some((alternate.grid, last_filled_line(alternate.grid)?)));
        let writer = match (alternate, primary) {
            (Some((grid, last)), Some(_)) => writer.line_break().lines_through(grid, last),
            (Some((grid, last)), None) => writer.lines_through(grid, last),
            (None, _) => writer,
        };
        writer.pen(Pen::default()).out.into_bytes()
    }
}

/// The last line of `grid`, counting the scrollback, that has a cell that differs from an
/// empty one.
fn last_filled_line(grid: &Grid<Cell>) -> Option<i32> {
    (grid.topmost_line().0..=grid.bottommost_line().0)
        .rev()
        .find(|&line| {
            let row = &grid[Line(line)];
            (0..row.len()).any(|column| row[Column(column)] != Cell::default())
        })
}

/// The attributes that a cell takes from the cursor when a character is written.
#[derive(Clone, Debug, PartialEq)]
struct Pen {
    fg: Color,
    bg: Color,
    flags: Flags,
    underline: Option<Color>,
    hyperlink: Option<Hyperlink>,
}

impl Pen {
    fn of(cell: &Cell) -> Pen {
        Pen {
            fg: cell.fg,
            bg: cell.bg,
            flags: cell.flags.difference(LAYOUT),
            underline: cell.underline_color(),
            hyperlink: cell.hyperlink(),
        }
    }

    /// Whether the two differ in what a select graphic rendition sequence sets.
    fn has_other_style(&self, other: &Pen) -> bool {
        (self.fg, self.bg, self.flags, self.underline)
            != (other.fg, other.bg, other.flags, other.underline)
    }
}

impl Default for Pen {
    fn default() -> Pen {
        Pen::of(&Cell::default())
    }
}

/// Whether the cells keep the marks that tie them to the placements of images
/// (`images/cells.rs`). Only a window that gets the images with the state can show them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Marks {
    Kept,
    #[default]
    Dropped,
}

/// The escape sequences written so far, and the attributes that the new terminal writes with
/// after them.
// The methods take and return the writer so that the parts of a state read as one chain.
#[derive(Clone, Debug, Default, PartialEq)]
struct Writer {
    out: String,
    pen: Pen,
    marks: Marks,
}

impl Writer {
    #[must_use]
    fn text(mut self, text: &str) -> Writer {
        self.out.push_str(text);
        self
    }

    #[must_use]
    fn number(mut self, number: impl Display) -> Writer {
        // Writing into a `String` can't fail.
        let _ = write!(self.out, "{number}");
        self
    }

    #[must_use]
    fn title(self, title: Option<&str>) -> Writer {
        match title {
            Some(title) => self.text("\x1b]2;").text(title).text("\x1b\\"),
            None => self,
        }
    }

    /// The colors that programs set: the 256 of the palette with OSC 4, and the foreground,
    /// the background and the cursor with OSC 10, 11 and 12. Programs can set no other.
    #[must_use]
    fn colors(self, colors: &[Option<Rgb>; COUNT]) -> Writer {
        let palette = (0..256).map(|index| (4, Some(index), colors[index]));
        let dynamic = [
            NamedColor::Foreground,
            NamedColor::Background,
            NamedColor::Cursor,
        ]
        .into_iter()
        .zip(10..)
        .map(|(named, code)| (code, None, colors[named as usize]));
        palette
            .chain(dynamic)
            .fold(self, |writer, (code, index, rgb)| {
                let Some(rgb) = rgb else {
                    return writer;
                };
                let writer = writer.text("\x1b]").number(code).text(";");
                let writer = match index {
                    Some(index) => writer.number(index).text(";"),
                    None => writer,
                };
                writer
                    .text("rgb:")
                    .number(format_args!("{:02x}/{:02x}/{:02x}", rgb.r, rgb.g, rgb.b))
                    .text("\x1b\\")
            })
    }

    /// Writes every line of `grid`, oldest first, from the top left corner of the screen.
    #[must_use]
    fn lines(self, grid: &Grid<Cell>) -> Writer {
        self.lines_through(grid, grid.bottommost_line().0)
    }

    /// Writes the lines of `grid` from its oldest through `bottom`. A line that wrapped gets no
    /// line break, so the new terminal wraps it too, and its reflow after a resize matches.
    #[must_use]
    fn lines_through(self, grid: &Grid<Cell>, bottom: i32) -> Writer {
        let (writer, _) =
            (grid.topmost_line().0..=bottom).fold((self, false), |(writer, continues), line| {
                let row = &grid[Line(line)];
                let writer = writer.line(row, continues);
                let wraps = row[Column(grid.columns() - 1)]
                    .flags
                    .contains(Flags::WRAPLINE);
                let writer = if wraps || line == bottom {
                    writer
                } else {
                    writer.line_break()
                };
                (writer, wraps)
            });
        writer
    }

    /// Writes the cells of `row` up to its last one that differs from an empty cell, and all
    /// of them when it wraps. `continues` says whether the line before wrapped into it.
    #[must_use]
    fn line(self, row: &Row<Cell>, continues: bool) -> Writer {
        let columns = row.len();
        let wraps = row[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
        let filled = (0..columns)
            .rposition(|column| row[Column(column)] != Cell::default())
            .map_or(0, |column| column + 1);
        // The first cell of a line that continues another makes the new terminal wrap.
        let written = match (wraps, continues) {
            (true, _) => columns,
            (false, true) => filled.max(1),
            (false, false) => filled,
        };
        let writer = (0..written).fold(self, |writer, column| writer.cell(&row[Column(column)]));
        // A wrap scrolls the line in with the background of its first cell, which the rest of
        // the line must not keep.
        if continues && written < columns && row[Column(0)].bg != Cell::default().bg {
            writer.pen(Pen::default()).text("\x1b[K")
        } else {
            writer
        }
    }

    /// Ends the line with the theme's style and no link. A line that scrolls in takes the
    /// background of the cursor. A restored text that is too long keeps its end from a line
    /// break, so each line after one must not rely on the style and link of the line before
    /// (`terminal_file::above_new_shell`).
    #[must_use]
    fn line_break(self) -> Writer {
        self.pen(Pen::default()).text("\r\n")
    }

    /// Writes `cell` at the cursor. The new terminal makes the spacers of a wide character
    /// itself when it writes the character.
    #[must_use]
    fn cell(self, cell: &Cell) -> Writer {
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            return self;
        }
        let pen = Pen::of(cell);
        let pen = match self.marks {
            Marks::Dropped if pen.hyperlink.as_ref().is_some_and(images::is_mark) => Pen {
                hyperlink: None,
                fg: images::foreground_without_mark(cell),
                ..pen
            },
            Marks::Dropped | Marks::Kept => pen,
        };
        let mut writer = self.pen(pen);
        writer.out.push(cell.c);
        writer.out.extend(cell.zerowidth().into_iter().flatten());
        writer
    }

    /// Makes the new terminal write with `pen` from now on.
    #[must_use]
    fn pen(self, pen: Pen) -> Writer {
        let writer = if pen.has_other_style(&self.pen) {
            self.style(&pen)
        } else {
            self
        };
        let mut writer = if pen.hyperlink == writer.pen.hyperlink {
            writer
        } else {
            match &pen.hyperlink {
                Some(link) => writer
                    .text("\x1b]8;id=")
                    .text(link.id())
                    .text(";")
                    .text(link.uri())
                    .text("\x1b\\"),
                None => writer.text("\x1b]8;;\x1b\\"),
            }
        };
        writer.pen = pen;
        writer
    }

    /// The select graphic rendition sequence of `pen`, from a reset.
    #[must_use]
    fn style(self, pen: &Pen) -> Writer {
        let writer = STYLES
            .iter()
            .filter(|(flag, _)| pen.flags.contains(*flag))
            .fold(self.text("\x1b[0"), |writer, (_, code)| {
                writer.text(";").text(code)
            });
        let writer = writer.color(pen.fg, 30, 90, 38);
        let writer = writer.color(pen.bg, 40, 100, 48);
        let writer = match pen.underline {
            Some(color) => writer.color(color, 58, 58, 58),
            None => writer,
        };
        writer.text("m")
    }

    /// The codes of `color`: `normal` plus the number of one of the first 8 colors,
    /// `bright` plus the number of one of the next 8, else `extended` with the index or the
    /// red, green and blue. The foreground and background of the theme need no code after the
    /// reset.
    #[must_use]
    fn color(self, color: Color, normal: u16, bright: u16, extended: u16) -> Writer {
        match color {
            Color::Named(named) if (named as usize) < 8 => {
                self.text(";").number(normal + named as u16)
            }
            Color::Named(named) if (named as usize) < 16 => {
                self.text(";").number(bright + named as u16 - 8)
            }
            // A program can't give a cell another of the theme's colors.
            Color::Named(_) => self,
            Color::Indexed(index) => self.text(";").number(extended).text(";5;").number(index),
            Color::Spec(rgb) => self
                .text(";")
                .number(extended)
                .text(";2;")
                .number(rgb.r)
                .text(";")
                .number(rgb.g)
                .text(";")
                .number(rgb.b),
        }
    }

    /// The modes that change neither where the cursor is nor how a character is written, and
    /// the line wrap, which the lines above needed on.
    #[must_use]
    fn modes(self, mode: TermMode) -> Writer {
        let default = TermMode::default();
        let writer = PRIVATE_MODES
            .iter()
            .filter(|(flag, _)| mode.contains(*flag) != default.contains(*flag))
            .fold(self, |writer, (flag, number)| {
                writer
                    .text("\x1b[?")
                    .number(number)
                    .text(if mode.contains(*flag) { "h" } else { "l" })
            });
        let writer = if mode.contains(TermMode::APP_KEYPAD) {
            writer.text("\x1b=")
        } else {
            writer
        };
        let writer = if mode.contains(TermMode::LINE_FEED_NEW_LINE) {
            writer.text("\x1b[20h")
        } else {
            writer
        };
        writer.keyboard(mode)
    }

    /// Pushes the Kitty keyboard flags of `mode` on the stack of the screen that shows, unless
    /// there are none.
    #[must_use]
    fn keyboard(self, mode: TermMode) -> Writer {
        match keyboard_flags(mode) {
            0 => self,
            flags => self.text("\x1b[>").number(flags).text("u"),
        }
    }

    /// The insert mode, which would move the cells that the cursor writes again.
    #[must_use]
    fn last_modes(self, mode: TermMode) -> Writer {
        if mode.contains(TermMode::INSERT) {
            self.text("\x1b[4h")
        } else {
            self
        }
    }

    /// Saves the cursor `saved`, as `ESC 7` did, unless nothing saved one.
    #[must_use]
    fn saved_cursor(self, saved: &Cursor<Cell>) -> Writer {
        if *saved == Cursor::default() {
            return self;
        }
        self.goto(saved.point.line.0, saved.point.column.0)
            .pen(Pen::of(&saved.template))
            .text("\x1b7")
    }

    /// Puts the cursor of `grid` where `cursor` is, waiting to wrap when it waits, and with
    /// its attributes.
    #[must_use]
    fn cursor(self, cursor: &Cursor<Cell>, grid: &Grid<Cell>) -> Writer {
        let line = cursor.point.line.0;
        let writer = if cursor.input_needs_wrap {
            // Writing the last character again leaves the cursor waiting to wrap after it.
            let row = &grid[cursor.point.line];
            let column = cursor.point.column;
            let column = if row[column].flags.contains(Flags::WIDE_CHAR_SPACER) {
                column - 1
            } else {
                column
            };
            self.goto(line, column.0).cell(&row[column])
        } else {
            self.goto(line, cursor.point.column.0)
        };
        writer.pen(Pen::of(&cursor.template))
    }

    #[must_use]
    fn goto(self, line: i32, column: usize) -> Writer {
        self.text("\x1b[")
            .number(line + 1)
            .text(";")
            .number(column + 1)
            .text("H")
    }

    /// The cursor's shape, unless no program set one, so the window draws the config file's.
    #[must_use]
    fn cursor_style(self, style: CursorStyle) -> Writer {
        let Some(style) = cursor::set_by_program(style) else {
            return self;
        };
        let number = match style.shape {
            CursorShape::Block | CursorShape::HollowBlock | CursorShape::Hidden => 2,
            CursorShape::Underline => 4,
            CursorShape::Beam => 6,
        } - u8::from(style.blinking);
        self.text("\x1b[").number(number).text(" q")
    }
}

#[cfg(test)]
mod tests;
