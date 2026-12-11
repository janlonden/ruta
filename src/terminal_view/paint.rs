//! Paints the visible character cells of a terminal, the cursor and the text an input method
//! composes, and passes mouse events in the text to the view. This module is in the shell.

use alacritty_terminal::index::{Column, Line, Point as GridPoint};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, Bounds, ContentMask, CursorStyle, Element, ElementId, ElementInputHandler, Entity, Font,
    FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    LayoutId, LineLayout, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, PathBuilder,
    Pixels, Point, ShapedLine, SharedString, StrikethroughStyle, Style, TextAlign, TextRun,
    UnderlineStyle, Window, fill, outline, point, px, relative, size,
};

use std::sync::Arc;

use super::TerminalView;
use super::images::{self, Layers, Part, Wanted};
use crate::character_cells::CharacterCellSize;
use crate::colors::{CharacterCellColors, Highlight, Theme};
use crate::cursor;
use crate::joining_characters::{self, Pen, Rect, Shape};
use crate::look::{
    self, BLOCK_CURSOR_OPACITY, CURSOR_THICKNESS, GLYPH_PLACE_TOLERANCE, HIGHLIGHT_SHARE,
    LINE_HEIGHT, TEXT_LINE_THICKNESS,
};
use crate::settings;
use crate::terminal_size::Size;

/// Paints the visible character cells of one terminal and resizes the PTY to fit.
pub(super) struct TerminalElement {
    /// The view whose terminal the element paints.
    pub(super) view: Entity<TerminalView>,
}

/// What one paint draws, laid out before it is drawn.
pub(super) struct Frame {
    images: Layers,
    backgrounds: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
    /// The joining characters, which Ruta draws itself instead of taking them from the font.
    joining: Vec<(Hsla, Shape)>,
    shaped_lines: Vec<(Point<Pixels>, ShapedLine)>,
    line_height: Pixels,
    hitbox: Hitbox,
    /// The pointer over the text: the pointing hand over a shown link, and the I-beam
    /// elsewhere.
    cursor_style: CursorStyle,
}

/// A stretch of character cells in one row that share a style.
struct Segment {
    column: usize,
    /// The column after the last character, where the segment can continue.
    end: usize,
    text: String,
    color: Hsla,
    /// The flags of the character cells that shape their text run, as `style_flags` keeps them.
    style: Flags,
    /// The byte in `text` where each character cell's text starts, kept once a character cell
    /// has more than one byte. While it is empty, character cell N starts at byte N.
    starts: Vec<usize>,
}

impl Segment {
    /// Appends the text of one character cell. The paint runs for every character cell on every
    /// frame, so the segment's text grows in place and its text run is made once, before shaping.
    fn push(&mut self, cell: &Cell) {
        let start = self.text.len();
        let cells = self.end - self.column;
        self.text.push(cell.c);
        self.text.extend(cell.zerowidth().into_iter().flatten());
        if !self.starts.is_empty() || self.text.len() > start + 1 {
            if self.starts.is_empty() {
                self.starts.extend(0..cells);
            }
            self.starts.push(start);
        }
        self.end += 1;
    }
}

/// The character cell, counted from a segment's first, whose text holds byte `index`, with
/// `starts` as `Segment::starts` keeps them.
fn character_cell_at(starts: &[usize], index: usize) -> usize {
    if starts.is_empty() {
        index
    } else {
        starts.partition_point(|&start| start <= index) - 1
    }
}

/// The x of each glyph of `layout` on the character cell of the character it starts at, in
/// the order of the runs. A glyph that shares its character cell with the glyph before it,
/// such as a combining mark, keeps its offset from that glyph.
fn placed_xs<'a>(
    layout: &'a LineLayout,
    starts: &'a [usize],
    width: Pixels,
) -> impl Iterator<Item = Pixels> + 'a {
    layout.runs.iter().flat_map(|run| &run.glyphs).scan(
        None,
        move |shift: &mut Option<(usize, Pixels)>, glyph| {
            let cell = character_cell_at(starts, glyph.index);
            let (_, by) = *shift
                .filter(|&(shifted, _)| shifted == cell)
                .get_or_insert((cell, width * cell as f32 - glyph.position.x));
            Some(glyph.position.x + by)
        },
    )
}

/// Whether a glyph at `x` is off its place at `placed`. GPUI's forced width leaves a glyph
/// within a pixel of its place where the font put it, and so does Ruta.
fn is_off(x: Pixels, placed: Pixels) -> bool {
    (x - placed).abs() > px(GLYPH_PLACE_TOLERANCE)
}

/// Puts each glyph of `line`, which a segment's text shaped, on the character cell of the
/// character it starts at, with `starts` as `Segment::starts` keeps them. GPUI's forced width
/// puts glyph N at N character cells, so a ligature that merges several characters into one
/// glyph would move every glyph after it.
fn place_on_character_cells(line: &mut ShapedLine, starts: &[usize], width: Pixels) {
    let layout: &LineLayout = line;
    if layout
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .zip(placed_xs(layout, starts, width))
        .all(|(glyph, x)| !is_off(glyph.position.x, x))
    {
        return;
    }
    // Only a segment with a ligature of several characters in one glyph gets here, and its
    // layout is made again on each frame, because GPUI keeps only the layout it shaped.
    let mut runs = layout.runs.clone();
    for (glyph, x) in runs
        .iter_mut()
        .flat_map(|run| &mut run.glyphs)
        .zip(placed_xs(layout, starts, width))
    {
        if is_off(glyph.position.x, x) {
            glyph.position.x = x;
        }
    }
    let placed_layout = LineLayout {
        font_size: layout.font_size,
        width: layout.width,
        ascent: layout.ascent,
        descent: layout.descent,
        runs,
        len: layout.len,
    };
    let layout: &mut Arc<LineLayout> = line;
    *layout = Arc::new(placed_layout);
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let base_font = look::font(cx);
        let font_size = px(look::font_size(cx));
        let character_cell_width = look::character_width(window, cx);
        let character_cell_height = (font_size * LINE_HEIGHT).round();
        let character_cell = CharacterCellSize {
            width: f32::from(character_cell_width),
            height: f32::from(character_cell_height),
        };
        let rows = self.view.update(cx, |view, _| {
            #[cfg(all(test, unix))]
            {
                view.paints += 1;
            }
            view.character_cell = character_cell;
            view.text_origin = bounds.origin;
            // While the size is held, the text keeps its columns and rows and the box clips it.
            if !view.size_is_held {
                view.size = character_cell
                    .terminal_size(f32::from(bounds.size.width), f32::from(bounds.size.height));
                view.pty.resize(Size {
                    columns: view.size.0,
                    lines: view.size.1,
                    cell_width: character_cell.width as u16,
                    cell_height: character_cell.height as u16,
                });
            }
            view.size.1
        });

        let pen = Pen {
            left: f32::from(bounds.origin.x),
            top: f32::from(bounds.origin.y),
            character_cell,
            line: look::scaled(TEXT_LINE_THICKNESS, cx),
            scale: window.scale_factor(),
        };

        let character_cell_origin = |column: usize, row: usize| {
            point(
                bounds.origin.x + character_cell_width * column as f32,
                bounds.origin.y + character_cell_height * row as f32,
            )
        };

        // The theme and the view are borrowed from `cx` until the last update below, because
        // this runs on every paint (`docs/rust-standards.md`, "Ownership and speed").
        let theme = look::theme(cx);
        let view = self.view.read(cx);
        let focused = view.focus_handle.is_focused(window);
        let blinked_off = view.is_blinked_off();
        let marked_text = view.marked_text.as_str();
        let search = view.search();
        let shown_link = view.shown_link();
        let (term, held_images) = view.pty.locked();
        let mut parts: Vec<Part> = Vec::new();
        let content = term.renderable_content();
        let cursor_shape = cursor::drawn_shape(
            content.cursor.shape,
            term.cursor_style(),
            settings::config(cx).cursor,
        );
        let display_offset = content.display_offset as i32;
        let mut marks = search
            .map(|search| search.marks(&term, GridPoint::new(Line(-display_offset), Column(0))));
        let mut backgrounds = Vec::new();
        let mut joining = Vec::new();
        let mut segments: Vec<Vec<Segment>> = (0..rows).map(|_| Vec::new()).collect();
        let cursor_point = content
            .mode
            .contains(TermMode::SHOW_CURSOR)
            .then_some(content.cursor.point);

        for indexed in content.display_iter {
            let cell = &indexed.cell;
            let row = (indexed.point.line.0 + display_offset) as usize;
            let column = indexed.point.column.0;
            if row >= rows as usize {
                continue;
            }
            if let Some(shown) = held_images.shown(cell) {
                parts.push(Part::new(row, column, &shown));
            }
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }

            let selected = content.selection.is_some_and(|range| {
                range.contains_cell(&indexed, content.cursor.point, cursor_shape)
            });
            let found = marks.as_mut().and_then(|marks| marks.at(indexed.point));
            let highlight = Highlight::new(found, selected);
            let CharacterCellColors {
                text: fg,
                background: bg,
            } = theme.character_cell_colors(cell, content.colors, highlight, HIGHLIGHT_SHARE);

            let wide = cell.flags.contains(Flags::WIDE_CHAR);
            if bg != theme.terminal_background {
                let width = if wide { 2. } else { 1. };
                backgrounds.push(fill(
                    Bounds::new(
                        character_cell_origin(column, row),
                        size(character_cell_width * width, character_cell_height),
                    ),
                    look::hsla(bg),
                ));
            }

            let color = look::hsla(fg);
            // A joining character leaves the row's segment, so the next character starts a
            // new one.
            if joining_characters::draw(cell.c, column, row, &pen, |shape| {
                joining.push((color, shape));
            }) {
                continue;
            }
            let underline = if shown_link.is_some_and(|link| link.has_character_cell(indexed.point))
            {
                Flags::UNDERLINE
            } else {
                Flags::empty()
            };
            let style = style_flags(cell.flags) | underline;
            // The character under the cursor gets a segment of its own, so a ligature over it
            // breaks apart (`docs/design.md`, Look). It stays apart while a blinking cursor is
            // hidden, so the text doesn't change with the blink.
            let alone = wide || cursor_point == Some(indexed.point);
            let row_segments = &mut segments[row];
            match row_segments.last_mut() {
                Some(last)
                    if !alone
                        && last.end == column
                        && last.color == color
                        && last.style == style =>
                {
                    last.push(cell);
                }
                _ => {
                    let mut segment = Segment {
                        column,
                        end: column,
                        text: String::new(),
                        color,
                        style,
                        starts: Vec::new(),
                    };
                    segment.push(cell);
                    // A wide character fills two columns, but the forced glyph width counts
                    // it as one, so it gets a segment of its own too.
                    if alone {
                        segment.end = usize::MAX;
                    }
                    row_segments.push(segment);
                }
            }
        }

        let cursor_row = content.cursor.point.line.0 + display_offset;
        let cursor_visible = (0..i32::from(rows)).contains(&cursor_row);
        let cursor_origin =
            character_cell_origin(content.cursor.point.column.0, cursor_row.max(0) as usize);
        let cursor_style = if shown_link.is_some() {
            CursorStyle::PointingHand
        } else {
            CursorStyle::IBeam
        };
        let mut cursor =
            (content.mode.contains(TermMode::SHOW_CURSOR) && cursor_visible && !blinked_off)
                .then(|| {
                    cursor_quad(
                        theme,
                        cursor_shape,
                        focused,
                        cursor_origin,
                        character_cell_width,
                        character_cell_height,
                    )
                })
                .flatten();
        let wanted = Wanted::of(&held_images, &parts, &view.decodes);
        drop(held_images);
        drop(term);

        // A `ShapedLine` holds about 3 KB inline, so each growth of a list that started empty
        // copied every line. Reserving the lines at once cut number 6 of `docs/performance.md`,
        // the frame time, from 0.542 to 0.524 ms in the test platform. One more for the
        // composing text.
        let mut shaped = Vec::with_capacity(segments.iter().map(Vec::len).sum::<usize>() + 1);
        for (row, row_segments) in segments.into_iter().enumerate() {
            for segment in row_segments {
                if draws_nothing(&segment.text, segment.style) {
                    continue;
                }
                let run = TextRun {
                    len: segment.text.len(),
                    ..text_run(&base_font, segment.color, segment.style)
                };
                let mut line = window.text_system().shape_line(
                    SharedString::from(segment.text),
                    font_size,
                    &[run],
                    Some(character_cell_width),
                );
                place_on_character_cells(&mut line, &segment.starts, character_cell_width);
                shaped.push((character_cell_origin(segment.column, row), line));
            }
        }

        if !marked_text.is_empty() && cursor_visible {
            // The composing text covers the cursor, underlined, as in other terminals.
            let mut run = text_run(&base_font, look::hsla(theme.foreground), Flags::UNDERLINE);
            run.len = marked_text.len();
            let line = window.text_system().shape_line(
                SharedString::from(marked_text),
                font_size,
                &[run],
                Some(character_cell_width),
            );
            backgrounds.push(fill(
                Bounds::new(cursor_origin, size(line.width, character_cell_height)),
                look::hsla(theme.terminal_background),
            ));
            shaped.push((cursor_origin, line));
            cursor = None;
        }

        let cursor_bounds = cursor_visible.then(|| {
            Bounds::new(
                cursor_origin,
                size(character_cell_width, character_cell_height),
            )
        });
        let images = self.view.update(cx, |view, cx| {
            view.cursor_bounds = cursor_bounds;
            view.decodes.update(wanted, window, cx);
            view.decodes.layers(&parts, bounds.origin, character_cell)
        });

        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.view
            .update(cx, |view, _| view.text_hitbox = Some(hitbox.clone()));
        Frame {
            images,
            backgrounds,
            cursor,
            joining,
            shaped_lines: shaped,
            line_height: character_cell_height,
            hitbox,
            cursor_style,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            images::paint(&mut frame.images.under_backgrounds, window);
            for quad in frame.backgrounds.drain(..) {
                window.paint_quad(quad);
            }
            images::paint(&mut frame.images.under_text, window);
            if let Some(cursor) = frame.cursor.take() {
                window.paint_quad(cursor);
            }
            for (color, shape) in frame.joining.drain(..) {
                match shape {
                    Shape::Fill(rect) => window.paint_quad(fill(bounds_of(rect), color)),
                    Shape::Shade(rect, shade) => {
                        window.paint_quad(fill(bounds_of(rect), color.opacity(shade.opacity())));
                    }
                    Shape::Polygon(polygon) => {
                        // The corners go to the path one at a time, because `add_polygon`
                        // takes a list and copies it into another. The path builder and the
                        // built path still allocate inside GPUI, and its API offers no buffer
                        // to reuse.
                        let mut path = PathBuilder::fill();
                        for (index, corner) in polygon.points().enumerate() {
                            let corner = point(px(corner.x), px(corner.y));
                            if index == 0 {
                                path.move_to(corner);
                            } else {
                                path.line_to(corner);
                            }
                        }
                        path.close();
                        // A polygon that fails to build is missing from this frame only, as a
                        // line of text that fails to paint is.
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    }
                }
            }
            // A line that fails to paint leaves a gap in this frame only, and the next frame
            // paints it again.
            for (origin, line) in &frame.shaped_lines {
                let _ = line.paint(
                    *origin,
                    frame.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            images::paint(&mut frame.images.over_text, window);
        });

        let focus_handle = self.view.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );

        let hitbox = frame.hitbox.clone();
        window.set_cursor_style(frame.cursor_style, &hitbox);
        window.on_mouse_event({
            let (hitbox, view, focus_handle) =
                (hitbox.clone(), self.view.clone(), focus_handle.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if !phase.bubble() || !hitbox.is_hovered(window) {
                    return;
                }
                // The first click on a terminal that doesn't have the keyboard only gives it the
                // keyboard, except a right-click that opens the context menu. It selects
                // nothing and reaches no program.
                let had_focus = focus_handle.is_focused(window);
                focus_handle.focus(window, cx);
                if !had_focus && !view.read(cx).opens_menu(event) {
                    cx.stop_propagation();
                    return;
                }
                let position = event.position - bounds.origin;
                if view.update(cx, |view, cx| view.mouse_down(position, event, cx)) {
                    // Only a press that holds a button follows the pointer out of the text. The
                    // context menu takes the pointer at once.
                    if view.read(cx).mouse.is_pressed() {
                        window.capture_pointer(hitbox.id);
                    }
                    cx.stop_propagation();
                }
            }
        });
        window.on_mouse_event({
            let (hitbox, view) = (hitbox.clone(), self.view.clone());
            move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let position = event.position - bounds.origin;
                let hovered = hitbox.is_hovered(window);
                view.update(cx, |view, cx| {
                    view.pointer_moved(position, hovered, event, window, cx);
                });
            }
        });
        window.on_mouse_event({
            let view = self.view.clone();
            move |event: &MouseUpEvent, phase, _, cx| {
                if phase.bubble() && view.read(cx).mouse.is_pressed() {
                    let position = event.position - bounds.origin;
                    view.update(cx, |view, cx| view.mouse_up(position, event, cx));
                }
            }
        });
    }
}

fn bounds_of(rect: Rect) -> Bounds<Pixels> {
    Bounds::from_corners(
        point(px(rect.left), px(rect.top)),
        point(px(rect.right), px(rect.bottom)),
    )
}

fn text_run(base_font: &Font, color: Hsla, flags: Flags) -> TextRun {
    let mut font = base_font.clone();
    if flags.contains(Flags::BOLD) {
        font.weight = FontWeight::BOLD;
    }
    if flags.contains(Flags::ITALIC) {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len: 0,
        font,
        color,
        background_color: None,
        underline: flags
            .intersects(Flags::ALL_UNDERLINES)
            .then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(TEXT_LINE_THICKNESS),
                wavy: flags.contains(Flags::UNDERCURL),
            }),
        strikethrough: flags
            .contains(Flags::STRIKEOUT)
            .then_some(StrikethroughStyle {
                color: Some(color),
                thickness: px(TEXT_LINE_THICKNESS),
            }),
    }
}

/// The flags that `text_run` reads, with every kind of underline but the curly one kept as
/// `UNDERLINE`. Character cells of one color with the same style flags get the same text run.
fn style_flags(flags: Flags) -> Flags {
    let underline = if flags.intersects(Flags::ALL_UNDERLINES) {
        Flags::UNDERLINE
    } else {
        Flags::empty()
    };
    flags & (Flags::BOLD | Flags::ITALIC | Flags::UNDERCURL | Flags::STRIKEOUT) | underline
}

/// Whether a segment's text, shaped with the style flags that `style_flags` keeps, would
/// paint no pixel. Blank text shows only the lines drawn under or through it.
fn draws_nothing(text: &str, style: Flags) -> bool {
    text.trim().is_empty() && !style.intersects(Flags::UNDERLINE | Flags::STRIKEOUT)
}

fn cursor_quad(
    theme: &Theme,
    shape: CursorShape,
    focused: bool,
    origin: Point<Pixels>,
    character_cell_width: Pixels,
    character_cell_height: Pixels,
) -> Option<PaintQuad> {
    let color = look::hsla(theme.cursor);
    let character_cell = Bounds::new(origin, size(character_cell_width, character_cell_height));
    if !focused {
        return Some(outline(character_cell, color, gpui::BorderStyle::Solid));
    }
    match shape {
        CursorShape::Hidden => None,
        CursorShape::Beam => Some(fill(
            Bounds::new(origin, size(px(CURSOR_THICKNESS), character_cell_height)),
            color,
        )),
        CursorShape::Underline => Some(fill(
            Bounds::new(
                point(
                    origin.x,
                    origin.y + character_cell_height - px(CURSOR_THICKNESS),
                ),
                size(character_cell_width, px(CURSOR_THICKNESS)),
            ),
            color,
        )),
        CursorShape::Block | CursorShape::HollowBlock => {
            Some(fill(character_cell, color.opacity(BLOCK_CURSOR_OPACITY)))
        }
    }
}

#[cfg(test)]
mod tests;
