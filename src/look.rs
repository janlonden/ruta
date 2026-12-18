//! The look from `docs/design.md`, section "Look": the named lengths and colors that draw the
//! app, and the one font at one size. This module is in the shell. Light or dark follows the
//! system setting, and the font and the colors come from the config file.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use alacritty_terminal::vte::ansi::Rgb;
use gpui::{
    App, BoxShadow, Div, Font, FontFallbacks, FontFeatures, FontWeight, Global, Hsla, IntoElement,
    ParentElement, Pixels, Point, Rgba, SharedString, Styled, TextRun, TruncateFrom, Window,
    WindowAppearance, div, point, px,
};

use crate::colors::{Theme, mix};
use crate::config::{self, KeyLabel};
use crate::markdown::task::Gap;
use crate::markdown::{Heading, LargeHeading};
use crate::preview::PillWidths;
use crate::sidebar::OPEN_FOLDER_MARK;
use crate::terminal_size::TextInsets;
use crate::themes::{Appearance, ThemeMode};
use crate::{font_size, settings, theme_trial};

/// The height of a line of terminal text, as a multiple of the font size.
pub(crate) const LINE_HEIGHT: f32 = 1.5;

/// The space between two boxes that show, and between such a box and the window's edge: two
/// terminals, and a terminal and the window's left, right and bottom edges (`docs/design.md`,
/// Look).
pub(crate) const BOX_SPACING: f32 = 8.;
/// The space around each terminal. Two terminals side by side are twice this far apart.
pub(crate) const GAP: f32 = BOX_SPACING / 2.;
/// How far from an edge, in pixels, a press grabs it: the edge between two terminals and the
/// sidebar's right edge. It covers the gap between two terminals and the outermost 2 pixels of
/// each, and stops short of the text.
pub(crate) const EDGE_REACH: f32 = GAP + 2.;
/// The corner of the window, which macOS draws.
const WINDOW_CORNER: f32 = 16.;
/// The corner of a terminal, concentric with the window's corner at the space between them.
pub(crate) const TERMINAL_CORNER: f32 = WINDOW_CORNER - BOX_SPACING;
/// The corner of a box over the grid: the palette, the preview's sheet, the context menu, a
/// confirmation, a tooltip and the problems with the config file.
pub(crate) const CORNER_RADIUS: f32 = 12.;
/// The space between an edge and text or a bare icon: a terminal's mark and text, and the
/// preview's sheet and its body.
pub(crate) const PADDING: f32 = 12.;
/// The space under a terminal's text, which stays above the search row while the row is open.
/// Text sits one inset from every edge.
pub(crate) const PADDING_BOTTOM: f32 = PADDING;
/// The height of a control at the default font size: a button, the switch of segments and a
/// sidebar entry.
pub(crate) const CONTROL_HEIGHT: f32 = 28.;
/// The space above and below a control in a bar: the Toolbar and the preview's two rows.
pub(crate) const BAR_PADDING_Y: f32 = 8.;
/// How much higher a terminal's title row is than a control, so the sidebar's entries start
/// where the terminals' text starts.
const TITLE_ROW_EXTRA: f32 = 4.;
/// The height of the toolbar at the top of the window at the default font size.
#[cfg(all(test, unix))]
pub(crate) const TOOLBAR_HEIGHT: f32 = CONTROL_HEIGHT + 2. * BAR_PADDING_Y;
/// The height of the row above a terminal's text with its mark and title at the default font
/// size.
#[cfg(all(test, unix))]
pub(crate) const TITLE_ROW_HEIGHT: f32 = CONTROL_HEIGHT + TITLE_ROW_EXTRA;

/// The width of a new window that has no saved bounds.
pub(crate) const DEFAULT_WINDOW_WIDTH: f32 = 1100.;
/// The height of a new window that has no saved bounds.
pub(crate) const DEFAULT_WINDOW_HEIGHT: f32 = 700.;
/// The smallest width the system lets a window shrink to.
pub(crate) const MIN_WINDOW_WIDTH: f32 = 400.;
/// The smallest height the system lets a window shrink to.
pub(crate) const MIN_WINDOW_HEIGHT: f32 = 250.;
/// How far from the window's left edge macOS draws the close, minimize and zoom buttons,
/// which sit at the toolbar's left end: where the sidebar's content starts, its inset and an
/// entry's padding.
const WINDOW_BUTTONS_X: f32 = SIDEBAR_INSET + ENTRY_PADDING;
/// The height of the close, minimize and zoom buttons that macOS draws.
const WINDOW_BUTTON_SIZE: f32 = 14.;
/// The toolbar never gets below this height, because the macOS window buttons need it.
const TOOLBAR_MINIMUM: f32 = 40.;
/// The width from the left edge of the close button to the right edge of the zoom button.
/// macOS 26 and later draw buttons 14 pixels wide, with 23 pixels from one button's left edge
/// to the next. Earlier versions draw smaller buttons, which leaves a wider gap after them.
const WINDOW_BUTTONS_SPAN: f32 = 60.;
/// How far the toolbar's content starts from the left edge on macOS, where the system draws
/// the close, minimize and zoom buttons over the toolbar. The zoom button gets the same space
/// after it as the items of the toolbar have between them.
pub(crate) const TOOLBAR_INSET_MACOS: f32 = WINDOW_BUTTONS_X + WINDOW_BUTTONS_SPAN + BAR_ITEM_GAP;
/// How far the toolbar's content starts from the left edge where no window buttons sit at its
/// left end: in macOS full screen, on Linux and on Windows. The sidebar's labels then start
/// where the text of the sidebar's entries starts (`docs/design.md`, Look).
pub(crate) const TOOLBAR_INSET: f32 = SIDEBAR_INSET + ENTRY_PADDING;
/// The width of each of the minimize, maximize and close buttons that Ruta draws at the
/// toolbar's right end on Windows, as Windows 11 draws them in a title bar.
pub(crate) const WINDOW_BUTTON_WIDTH: f32 = 46.;
/// The size of the glyph on a window button on Windows, as Windows 11 draws it.
pub(crate) const WINDOW_BUTTON_GLYPH_SIZE: f32 = 10.;
/// How far the front square of the restore glyph sits below, and the square behind it right
/// of, the glyph's edge, when a system without `WINDOW_BUTTON_FONT` draws it as lines.
pub(crate) const WINDOW_BUTTON_RESTORE_OFFSET: f32 = 2.;
/// The font of the glyphs on the window buttons. Windows 11 has it, and Windows 10 lacks it.
pub(crate) const WINDOW_BUTTON_FONT: &str = "Segoe Fluent Icons";
/// The background of the close button under the pointer: the red of Windows 11.
pub(crate) const CLOSE_BUTTON_HOVER: Rgb = crate::colors::rgb(0x00c4_2b1c);
/// The glyph of the close button under the pointer, white on the red as in Windows 11.
pub(crate) const CLOSE_BUTTON_HOVER_GLYPH: Rgb = crate::colors::rgb(0x00ff_ffff);
/// The space between the items of a row at the top: the sidebar's two labels and the items
/// in the middle of the toolbar, the entries of the minimized bar, and the field and the
/// labels of a terminal's search row.
pub(crate) const BAR_ITEM_GAP: f32 = 20.;
/// The space at the ends of each part of the toolbar: after the sidebar's labels, and at both
/// ends of the middle, of the minimized bar and of the pills. Two items of neighbouring parts
/// are then as far apart as two items of one part (`docs/design.md`, Toolbar).
pub(crate) const BAR_PART_PADDING: f32 = BAR_ITEM_GAP / 2.;
/// The space between the last pill's box and the toolbar's right end. It is how far the
/// terminals' boxes are from the window's right edge, so the pill's box ends where theirs end
/// (`docs/design.md`, Toolbar).
pub(crate) const TOOLBAR_END_INSET: f32 = 2. * GAP;
/// The space after the toolbar's last part while no pill shows. With that part's
/// `BAR_PART_PADDING`, its last text ends where a pill's text would end.
pub(crate) const TOOLBAR_TEXT_END: f32 = TOOLBAR_END_INSET + PILL_PADDING_X - BAR_PART_PADDING;
/// The largest part of the toolbar's width right of the sidebar's labels that the minimized
/// bar takes.
pub(crate) const MINIMIZED_BAR_MAX_WIDTH: f32 = 0.5;
/// The widest a minimized terminal's title shows whole in the minimized bar at the default
/// font size: 24 characters of SF Mono at 12 pixels, which are 178.03 wide.
pub(crate) const MINIMIZED_TITLE_MAX_WIDTH: f32 = 179.;
/// The width that a title wider than `MINIMIZED_TITLE_MAX_WIDTH` is cut to with its ellipsis,
/// at the default font size: 23 characters of SF Mono at 12 pixels, which are 170.61 wide. So
/// a cut title shows 22 characters and the ellipsis, as Jan chose from variant A of the
/// terminal chrome prototype.
pub(crate) const MINIMIZED_TITLE_CUT_WIDTH: f32 = 171.;
/// The width the toolbar keeps of the folder before it hides it, at the default font size:
/// 12 characters of SF Mono at 12 pixels, which are 89.02 wide.
pub(crate) const FOLDER_FLOOR: f32 = 90.;
/// The width the toolbar keeps of the branch before it hides it, at the default font size:
/// 16 characters of SF Mono at 12 pixels, which are 118.69 wide.
pub(crate) const BRANCH_FLOOR: f32 = 119.;
/// The width and height of a terminal's mark.
pub(crate) const MARK_SIZE: f32 = 7.;
/// The line around a terminal's dot mark, which shows as a hollow ring while the terminal is
/// idle.
pub(crate) const MARK_RING_THICKNESS: f32 = 1.;
/// The width and height of the cross and the check of the ended mark, which stand out of the
/// place of `MARK_SIZE` by the same amount on each side, so the title starts where it starts
/// after a dot.
pub(crate) const ENDED_MARK_SIZE: f32 = 9.;
/// The thickness of the lines of the cross and the check of the ended mark.
pub(crate) const ENDED_MARK_THICKNESS: f32 = 1.6;
/// The cross of the ended mark of a failed command: lines through these points, each a share
/// of `ENDED_MARK_SIZE` from the top left corner.
pub(crate) const ENDED_MARK_CROSS: [&[(f32, f32)]; 2] =
    [&[(0.18, 0.18), (0.82, 0.82)], &[(0.82, 0.18), (0.18, 0.82)]];
/// The check of the ended mark of a finished command, as `ENDED_MARK_CROSS` gives the cross.
pub(crate) const ENDED_MARK_CHECK: [&[(f32, f32)]; 1] =
    [&[(0.13, 0.54), (0.39, 0.8), (0.87, 0.21)]];
/// How much of the accent covers a terminal that a dragged title would swap with.
pub(crate) const DROP_TARGET_OPACITY: f32 = 0.15;

/// The width of a character cell when the font has no advance for "m".
pub(crate) const FALLBACK_CHARACTER_CELL_WIDTH: f32 = 8.;
/// The thickness of an underline, a strikethrough and a light line of a joining character in
/// a terminal's text.
pub(crate) const TEXT_LINE_THICKNESS: f32 = 1.;
/// How far a glyph of a terminal's text may lie from its character cell's place before Ruta
/// moves it there. GPUI's forced width leaves a glyph within this distance where the font put it.
pub(crate) const GLYPH_PLACE_TOLERANCE: f32 = 1.;
/// The thickness of the beam and the underline cursor.
pub(crate) const CURSOR_THICKNESS: f32 = 2.;
/// How long a blinking cursor shows, and then how long it hides, as in xterm.
pub(crate) const CURSOR_BLINK: Duration = Duration::from_millis(530);
/// How opaque the block cursor of the focused terminal is.
pub(crate) const BLOCK_CURSOR_OPACITY: f32 = 0.6;
/// How much of the accent the background of selected text has, and how much of the yellow of
/// the 16 colors the background of a match has that isn't the current one.
pub(crate) const HIGHLIGHT_SHARE: f32 = 0.35;
/// How many lines of text the explanation under the settings sheet's list has room for: the
/// key and two lines that explain it. The sheet keeps its height as the selection moves.
pub(crate) const SETTINGS_EXPLANATION_LINES: f32 = 3.;

/// The width of the palette, the file search and the search in files at the default font size,
/// wide enough for the longest label next to its Linux key.
pub(crate) const PALETTE_WIDTH: f32 = 580.;
/// The space around the palette's query, left and right, so the query starts where the text
/// of the rows under it starts.
pub(crate) const QUERY_PADDING_X: f32 = LIST_PADDING + ROW_PADDING;
/// The space above the palette's query.
pub(crate) const QUERY_PADDING_TOP: f32 = 12.;
/// The space under the palette's query. With the space around the rows it puts the first row
/// as far below the query as the box's edge is above it, and that space sets the query apart
/// from the rows.
pub(crate) const QUERY_PADDING_BOTTOM: f32 = QUERY_PADDING_TOP - LIST_PADDING;
/// The space between the edge of the palette, the file search or the context menu and its
/// rows.
pub(crate) const LIST_PADDING: f32 = 4.;
/// The height of a row of the palette, the file search, the context menu, the confirmation's
/// answers and the sidebar at the default font size.
pub(crate) const ROW_HEIGHT: f32 = 26.;
/// The space between a row's left or right edge and its text, in the palette, the file
/// search, the context menu and the confirmation's answers. It is a sidebar entry's, so every
/// selectable row starts its text at one inset. Jan picked it in prototype 09.
pub(crate) const ROW_PADDING: f32 = ENTRY_PADDING;
/// The space between a row's label and its key in the palette and the context menu.
pub(crate) const ROW_GAP: f32 = 16.;
/// The width of the context menu at the default font size, wide enough for the longest
/// label next to a Linux key.
pub(crate) const MENU_WIDTH: f32 = 340.;
/// The least space between the context menu and the window's edge. It is how far the
/// terminals' boxes are from the window's edges, so a menu moved inside the window ends where
/// the terminals end.
pub(crate) const MENU_MARGIN: f32 = 2. * GAP;
/// The width of a confirmation at the default font size.
pub(crate) const CONFIRMATION_WIDTH: f32 = 420.;
/// The space between a confirmation's edge and its content.
pub(crate) const CONFIRMATION_PADDING: f32 = 16.;
/// The space between a confirmation's message, its detail and its answers.
pub(crate) const CONFIRMATION_GAP: f32 = 6.;
/// The space between two answers of a confirmation.
pub(crate) const ANSWER_GAP: f32 = 6.;
/// The extra space above a confirmation's answers.
pub(crate) const ANSWERS_TOP: f32 = 8.;
/// The extra space between the welcome's rows to read, its action rows and its note, as above
/// a confirmation's answers.
pub(crate) const WELCOME_SPACE: f32 = ANSWERS_TOP;
/// The corner of a row of the palette, the file search and the context menu, of a
/// confirmation's answer, of an entry of the sidebar, of a dragged sidebar entry and of a
/// button: concentric with a box's corner at the space between the box's edge and its rows.
pub(crate) const ROW_CORNER: f32 = CORNER_RADIUS - LIST_PADDING;
/// The corner of the gray of the preview's marked line.
pub(crate) const MARKED_ROW_CORNER: f32 = 6.;
/// How far the gray of the preview's marked line starts before the line's text: its corner, so
/// the gray's straight edge starts where the text starts. Jan picked it in prototype 09.
pub(crate) const MARKED_ROW_LEAD: f32 = MARKED_ROW_CORNER;

/// The width of the sidebar at the default font size.
pub(crate) const SIDEBAR_WIDTH: f32 = 260.;
/// The space between the sidebar's left edge and its entries, and under its last entry. It
/// matches how far the terminals' boxes are from the window's left and bottom edges.
pub(crate) const SIDEBAR_INSET: f32 = 2. * GAP;
/// The space above the sidebar's first row. It is the gap above each terminal, so the first
/// row starts level with the first terminal's top (`docs/design.md`, Look).
pub(crate) const SIDEBAR_TOP_INSET: f32 = GAP;
/// The space between the sidebar's right edge and its entries. With the gap left of each
/// terminal, it puts the entries as far from the grid as two terminals are from each other
/// (`docs/design.md`, Look).
pub(crate) const SIDEBAR_RIGHT_INSET: f32 = GAP;
/// The space between the left or right edge of a sidebar entry or heading and its content.
pub(crate) const ENTRY_PADDING: f32 = 8.;
/// The space between the parts of a title, an entry or an action: a mark, a text, a key and
/// each line count of a change. It holds in a terminal's title row, in the minimized bar, in the
/// toolbar's "Commands" label, in the sidebar's entries and in the preview's actions.
pub(crate) const PART_GAP: f32 = 6.;
/// The space after each modifier symbol of a key label on macOS, such as after `⇧` and `⌘` in
/// `⇧⌘P`, at the default font size: 0.3 times the font size.
const KEY_SYMBOL_GAP: f32 = 3.6;

/// How opaque the veil over the terminals is while the preview is open: the window's
/// background at this opacity, so the terminals show through it.
pub(crate) const VEIL_OPACITY: f32 = 0.72;
/// The widest the preview's sheet gets at the default font size: a text file's line numbers of
/// up to four digits and 80 characters on one row. Only an image drawn wider than its body
/// widens it.
pub(crate) const SHEET_WIDTH: f32 = 700.;
/// The space between the grid's edge and a sheet or a box over the grid: above a sheet and a
/// box, below a sheet, and at each side when the grid is narrower than the sheet or the box.
pub(crate) const SHEET_MARGIN: f32 = 24.;
/// The space that Kit's editor keeps at its left, before the line numbers. Kit sets its editor's
/// padding from its size on every render and takes none from Ruta, so this names Kit's number.
pub(crate) const KIT_EDITOR_GUTTER_PADDING: f32 = 6.;
/// The space that Kit's editor keeps at its right, where its text wraps. Kit takes none from
/// Ruta, so this names Kit's number.
pub(crate) const KIT_EDITOR_PADDING_X: f32 = 10.;
/// The height of a line of a diff in the preview, as a multiple of the font size. Kit's diff
/// draws it and takes no size from Ruta, so this and the three values after it name what Kit
/// draws, for "Look" in `docs/design.md`, and no code reads them.
#[expect(dead_code, reason = "Kit's diff takes no size from Ruta")]
pub(crate) const KIT_DIFF_LINE_HEIGHT: f32 = 1.6;
/// The height of the row at the start of a hunk of a diff, at every font size. Kit draws it.
#[expect(dead_code, reason = "Kit's diff takes no size from Ruta")]
pub(crate) const KIT_HUNK_ROW_HEIGHT: f32 = 24.;
/// The space at the left and the right of the text of the row at the start of a hunk. Kit
/// draws it.
#[expect(dead_code, reason = "Kit's diff takes no size from Ruta")]
pub(crate) const KIT_HUNK_ROW_PADDING_X: f32 = 12.;
/// The size of the text of the row at the start of a hunk, at every font size. Kit draws it.
#[expect(dead_code, reason = "Kit's diff takes no size from Ruta")]
pub(crate) const KIT_HUNK_TEXT_SIZE: f32 = 12.;
/// The space between two pills in the row of the preview's actions.
pub(crate) const PILL_GAP: f32 = 8.;
/// The space between a pill's left or right edge and its label or key.
const PILL_PADDING_X: f32 = 10.;
/// The space between a sheet's right edge and a pill in its top right corner: the Preview's
/// "Close", the settings sheet's "Close" and the "Back" of "Choose theme". The pill ends its
/// box where the text under it ends. The preview's title row has it at its left too, and its
/// Search row at its right. Jan picked it, variant Y of prototype 08.
pub(crate) const CORNER_PILL_INSET: f32 = QUERY_PADDING_X;
/// The space between a pill's top or bottom edge and its label.
const PILL_PADDING_Y: f32 = 4.;
/// The space around a tooltip, which keeps it off the pointer. It is Kit's `m_3`, which GPUI
/// counts from the pointer.
const TOOLTIP_MARGIN: f32 = 12.;
/// What the update pill shows in place of its label in a narrow toolbar.
pub(crate) const UPDATE_PILL_ICON: &str = "↓";
/// What the notifications pill shows in place of its label in a narrow toolbar: the dot of the
/// attention mark, which Claude Code's notifications bring. SF Mono has the glyph, and a font
/// without it gets it from the platform's fallback (`docs/design.md`, Look).
pub(crate) const NOTIFICATIONS_PILL_ICON: &str = "●";
/// The space between a file's name and its folder: in the preview's title row, in a row of the
/// file search and in a heading of the search in files. A sidebar entry keeps `PART_GAP`
/// between them, because the sidebar is narrow (`docs/design.md`, Look).
pub(crate) const NAME_FOLDER_GAP: f32 = 10.;
/// The space between the column of keys and the column of values in the frontmatter of
/// Rendered Markdown.
pub(crate) const FRONTMATTER_KEY_GAP: f32 = 18.;
/// The size of the frontmatter of Rendered Markdown, as a multiple of the size of its prose.
const FRONTMATTER_SCALE: f32 = 0.92;
/// The space between the sheet's left or right edge and the text of Rendered Markdown.
pub(crate) const MARKDOWN_PADDING: f32 = 24.;
/// The font of the prose of Rendered Markdown: GPUI's name for the system's sans-serif. Code
/// blocks and inline code keep the one font (`docs/design.md`, Look).
pub(crate) const MARKDOWN_FONT: &str = ".SystemUIFont";
/// The size of the prose of Rendered Markdown, as a multiple of the font size.
const MARKDOWN_BODY_SCALE: f32 = 1.15;
/// The height of a line of Rendered Markdown, as a multiple of its size.
pub(crate) const MARKDOWN_LINE_HEIGHT: f32 = 1.6;
/// The space between two paragraphs of Rendered Markdown, as a multiple of the size of its
/// prose.
const MARKDOWN_PARAGRAPH_GAP: f32 = 0.9;
/// The size of inline code in Rendered Markdown, as a multiple of the size of its prose.
const INLINE_CODE_SCALE: f32 = 0.9;
/// How much of the text color the background of inline code in Rendered Markdown has.
pub(crate) const INLINE_CODE_MIX: f32 = 0.09;
/// How much of the text color the background of a box in Rendered Markdown has: a table and
/// the frontmatter.
pub(crate) const MARKDOWN_BOX_MIX: f32 = 0.045;
/// How much of the text color the background of a table's head row in Rendered Markdown has.
pub(crate) const TABLE_HEAD_MIX: f32 = 0.09;
/// The space between the left or right edge of a box in Rendered Markdown and its text: a
/// table's cell and the frontmatter. It is also the space between a quote's bar and its text.
pub(crate) const MARKDOWN_BOX_PADDING_X: f32 = 14.;
/// How far Kit's label of a code block's language ends from the block's right edge in Rendered
/// Markdown. Kit draws the label at its own place and takes none from Ruta, so this names
/// Kit's number.
pub(crate) const KIT_CODE_LABEL_INSET: f32 = 12.;
/// The space between the left or right edge of a code block in Rendered Markdown and its code,
/// which ends where the label of its language ends.
pub(crate) const CODE_BLOCK_PADDING_X: f32 = KIT_CODE_LABEL_INSET;
/// The space between the top or bottom edge of a table's cell or the frontmatter in Rendered
/// Markdown and its text.
pub(crate) const MARKDOWN_BOX_PADDING_Y: f32 = 8.;
/// The corner of a box in Rendered Markdown: a table, a code block and the frontmatter. It is
/// smaller than the code block's padding, so the code starts past the corner.
pub(crate) const MARKDOWN_BOX_CORNER: f32 = 8.;
/// The thickness of a quote's bar and of a rule in Rendered Markdown.
pub(crate) const MARKDOWN_BAR_THICKNESS: f32 = 3.;
/// How much of the text color a quote's bar in Rendered Markdown has.
pub(crate) const QUOTE_BAR_MIX: f32 = 0.2;
/// How much of the text color a quote's text in Rendered Markdown has.
pub(crate) const QUOTE_TEXT_MIX: f32 = 0.7;
/// The width of a rule in Rendered Markdown, a short bar in the middle of the sheet, because no
/// hairline is drawn anywhere.
pub(crate) const RULE_WIDTH: f32 = 40.;
/// How much of the text color a rule in Rendered Markdown has.
pub(crate) const RULE_MIX: f32 = 0.16;
/// The space above and under a rule in Rendered Markdown.
pub(crate) const RULE_SPACE: f32 = 10.;
/// The sizes of the large headings of Rendered Markdown, level 1 first, as multiples of the
/// size of its prose.
const MARKDOWN_HEADING_SCALES: [f32; 3] = [1.8, 1.35, 1.1];
/// The space between two items of a task list in Rendered Markdown, as a multiple of the size
/// of its prose, as GPUI Kit puts between two items of any other list.
const MARKDOWN_ITEM_GAP: f32 = 0.25;
/// The side of the checkbox of a task list item in Rendered Markdown, as a multiple of the
/// size of its prose.
const TASK_BOX_SCALE: f32 = 0.8;
/// The corner of the checkbox of a task list item in Rendered Markdown.
pub(crate) const TASK_BOX_CORNER: f32 = 3.;
/// The line of the checkbox of a task list item in Rendered Markdown and of its check. It is
/// the ring of an idle terminal's mark, because "Look" in `docs/design.md` draws the checkbox
/// as that mark.
pub(crate) const TASK_BOX_THICKNESS: f32 = MARK_RING_THICKNESS;
/// The space between the checkbox of a task list item in Rendered Markdown and its text.
pub(crate) const TASK_BOX_GAP: f32 = 8.;
/// The check in the checkbox of a done task: a line through these points, each a share of the
/// side of the box's inside from its top left corner.
pub(crate) const TASK_CHECK: [(f32, f32); 3] = [(0.24, 0.52), (0.42, 0.7), (0.76, 0.3)];

/// The weight of the one font, which all text has unless a weight below gives it its own.
pub(crate) const TEXT_WEIGHT: FontWeight = FontWeight::NORMAL;
/// The weight of terminal text that the shell marks bold.
pub(crate) const BOLD_TEXT_WEIGHT: FontWeight = FontWeight::BOLD;
/// The weight of a terminal's title in its title row.
pub(crate) const TITLE_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the sidebar's label in the toolbar that names the current view.
pub(crate) const CURRENT_VIEW_LABEL_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the last key of a key label, such as `P` in `⇧⌘P`, because the eye looks for
/// the letter.
pub(crate) const KEY_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the current one of a few options in a row: a value of a selected choice in
/// the settings sheet, and "Light" or "Dark" in "Choose theme".
pub(crate) const CURRENT_OPTION_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of a confirmation's message.
pub(crate) const CONFIRMATION_MESSAGE_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of a file's name beside its dim folder: in the preview's title row and in a
/// heading of the search in files.
pub(crate) const FILE_NAME_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the heading "Welcome to Ruta".
pub(crate) const WELCOME_HEADING_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the config key at the top of the settings sheet's explanation.
pub(crate) const CONFIG_KEY_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of each match in a line of the search in files.
pub(crate) const MATCH_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of a table's head row in Rendered Markdown.
pub(crate) const TABLE_HEAD_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// The weight of the headings of levels 1 to 3 of Rendered Markdown.
pub(crate) const LARGE_HEADING_WEIGHT: FontWeight = FontWeight::SEMIBOLD;
/// The weight of the headings of levels 4 to 6 of Rendered Markdown.
pub(crate) const LOWER_HEADING_WEIGHT: FontWeight = FontWeight::MEDIUM;

/// How much of the text color a selected entry's background has.
pub(crate) const SELECTION_STRENGTH: f32 = 0.06;

/// A shadow under a box.
struct Shadow {
    /// How far the shadow falls below the box.
    drop: f32,
    /// How far the shadow blurs, as CSS and the prototypes count it.
    blur: f32,
    /// How opaque the black of the shadow is.
    opacity: f32,
}

/// The shadows under a box over the grid in dark mode: one close to the box and one wide.
const BOX_SHADOWS_DARK: [Shadow; 2] = [
    Shadow {
        drop: 2.,
        blur: 8.,
        opacity: 0.3,
    },
    Shadow {
        drop: 16.,
        blur: 44.,
        opacity: 0.45,
    },
];
/// The shadows under a box over the grid in light mode, which are fainter because the window
/// is bright.
const BOX_SHADOWS_LIGHT: [Shadow; 2] = [
    Shadow {
        drop: 1.,
        blur: 6.,
        opacity: 0.08,
    },
    Shadow {
        drop: 12.,
        blur: 36.,
        opacity: 0.18,
    },
];
/// The shadow under the problems with the config file in dark mode.
const PROBLEMS_SHADOW_DARK: [Shadow; 1] = [Shadow {
    drop: 4.,
    blur: 16.,
    opacity: 0.3,
}];
/// The shadow under the problems with the config file in light mode.
const PROBLEMS_SHADOW_LIGHT: [Shadow; 1] = [Shadow {
    drop: 4.,
    blur: 16.,
    opacity: 0.12,
}];

/// Whether the system appearance is dark. On macOS a forced `theme-mode` is the appearance
/// that the windows report.
struct Dark(bool);

impl Global for Dark {}

/// The colors of the appearance that shows, from the config file, or the theme on trial.
pub(crate) fn theme(cx: &App) -> &Theme {
    if let Some((_, theme)) = theme_trial::shown(cx) {
        return theme;
    }
    let config = settings::config(cx);
    if is_dark(cx) {
        &config.dark
    } else {
        &config.light
    }
}

/// Whether the system has `WINDOW_BUTTON_FONT`.
struct WindowButtonFont(bool);

impl Global for WindowButtonFont {}

/// Records whether `installed`, the font families of the system, has `WINDOW_BUTTON_FONT`.
pub(crate) fn record_window_button_font_installed(installed: &[String], cx: &mut App) {
    cx.set_global(WindowButtonFont(config::is_installed(
        WINDOW_BUTTON_FONT,
        installed,
    )));
}

/// Whether the window buttons draw their glyphs from `WINDOW_BUTTON_FONT`. Without it they
/// draw lines.
pub(crate) fn has_window_button_font(cx: &App) -> bool {
    matches!(
        cx.try_global::<WindowButtonFont>(),
        Some(WindowButtonFont(true))
    )
}

/// The appearance that shows: the windows' own appearance, unless the theme on trial is of the
/// other appearance.
pub(crate) fn appearance(cx: &App) -> Appearance {
    match theme_trial::shown(cx) {
        Some((appearance, _)) => appearance,
        None => own_appearance(cx),
    }
}

/// The appearance that the windows show without a theme on trial: the system's, unless
/// `theme-mode` forces one.
pub(crate) fn own_appearance(cx: &App) -> Appearance {
    let system = match cx.try_global::<Dark>() {
        Some(Dark(true)) => Appearance::Dark,
        Some(Dark(false)) | None => Appearance::Light,
    };
    settings::config(cx).theme_mode.appearance(system)
}

/// Gives the parts of every window that the system draws, such as the macOS window buttons,
/// the appearance that `mode` forces, or the system's. On macOS the windows then report the
/// forced appearance, and they report the system's again once `mode` forces none.
pub(crate) fn force_appearance(mode: ThemeMode, cx: &App) {
    cx.set_window_appearance(mode.forced().map(|appearance| match appearance {
        Appearance::Light => WindowAppearance::Light,
        Appearance::Dark => WindowAppearance::Dark,
    }));
}

/// Whether the dark appearance shows.
pub(crate) fn is_dark(cx: &App) -> bool {
    appearance(cx) == Appearance::Dark
}

/// The family of the one font, from the config file. GPUI Kit's theme takes only the family,
/// and Kit's views inherit the fallbacks from the window's text style.
pub(crate) fn font_family(cx: &App) -> SharedString {
    SharedString::from(&settings::config(cx).font_family)
}

/// The font features of `font.ligatures = false`. The text systems of macOS, Linux and Windows
/// each turn `liga` and `calt` on by default. Every frame shares the one list.
static NO_LIGATURES: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![("liga".into(), 0), ("calt".into(), 0)])));

/// The one font with the fallbacks and the ligatures of the config file. The platform skips a
/// family that isn't installed, so the list needs no check.
pub(crate) fn font(cx: &App) -> Font {
    let config = settings::config(cx);
    let fallbacks = &config.font_fallbacks;
    Font {
        weight: TEXT_WEIGHT,
        fallbacks: (!fallbacks.is_empty()).then(|| FontFallbacks(Arc::clone(fallbacks))),
        features: if config.ligatures {
            FontFeatures::default()
        } else {
            NO_LIGATURES.clone()
        },
        ..gpui::font(font_family(cx))
    }
}

/// The height of a line of a `div`'s text in `window`: GPUI's default line height for the font
/// size, snapped to device pixels as GPUI snaps it when it lays the text out.
pub(crate) fn text_line_height(window: &Window, cx: &App) -> f32 {
    let line_height = gpui::TextStyle::default()
        .line_height
        .to_pixels(px(font_size(cx)).into(), window.rem_size());
    f32::from(window.pixel_snap(line_height))
}

/// The height of a pill: one line of text with the pill's padding above and below it.
pub(crate) fn pill_height(window: &Window, cx: &App) -> f32 {
    text_line_height(window, cx) + 2. * PILL_PADDING_Y
}

/// `element` with the text style of a window's root: the one font, the font size and the text
/// color. A view drawn outside a window's root, such as a dialog or a dragged entry, takes it
/// too, because it inherits no text style.
pub(crate) fn root_text<E: Styled>(element: E, cx: &App) -> E {
    element
        .font(font(cx))
        .text_size(px(font_size(cx)))
        .text_color(hsla(theme(cx).foreground))
}

/// The font size of every window: `font.size` plus the change that the commands made.
pub(crate) fn font_size(cx: &App) -> f32 {
    font_size::size(
        settings::config(cx).font_size,
        settings::font_size_change(cx),
    )
}

/// The size of the prose of Rendered Markdown, which the sizes of its headings and its inline
/// code follow.
pub(crate) fn markdown_body_size(cx: &App) -> f32 {
    font_size(cx) * MARKDOWN_BODY_SCALE
}

/// The height of a line of the prose of Rendered Markdown, which an arrow key scrolls.
pub(crate) fn markdown_line_height(cx: &App) -> f32 {
    markdown_body_size(cx) * MARKDOWN_LINE_HEIGHT
}

/// The space between two paragraphs of Rendered Markdown.
pub(crate) fn markdown_paragraph_gap(cx: &App) -> f32 {
    markdown_body_size(cx) * MARKDOWN_PARAGRAPH_GAP
}

/// The size of inline code in Rendered Markdown.
pub(crate) fn inline_code_size(cx: &App) -> f32 {
    markdown_body_size(cx) * INLINE_CODE_SCALE
}

/// The size of the keys and values of the frontmatter of Rendered Markdown.
pub(crate) fn frontmatter_size(cx: &App) -> f32 {
    markdown_body_size(cx) * FRONTMATTER_SCALE
}

/// The space `gap` between two items of a task list in Rendered Markdown, or between two
/// blocks of an item.
pub(crate) fn task_list_gap(gap: Gap, cx: &App) -> f32 {
    match gap {
        Gap::Item => markdown_body_size(cx) * MARKDOWN_ITEM_GAP,
        Gap::Paragraph => markdown_paragraph_gap(cx),
    }
}

/// The side of the checkbox of a task list item in Rendered Markdown, in whole pixels, so its
/// lines stay sharp.
pub(crate) fn task_box_size(cx: &App) -> f32 {
    (markdown_body_size(cx) * TASK_BOX_SCALE).round()
}

/// The size of `heading` in Rendered Markdown, as a multiple of the size of its prose
/// (`docs/design.md`, Look).
pub(crate) fn markdown_heading_scale(heading: Heading) -> f32 {
    let [first, second, third] = MARKDOWN_HEADING_SCALES;
    match heading {
        Heading::Large(LargeHeading::First) => first,
        Heading::Large(LargeHeading::Second) => second,
        Heading::Large(LargeHeading::Third) => third,
        Heading::Lower => 1.,
    }
}

/// The length of a part of the layout that grows with the font size: `at_default` pixels
/// at the default size, in whole pixels.
pub(crate) fn scaled(at_default: f32, cx: &App) -> f32 {
    scaled_at(at_default, font_size(cx))
}

/// `at_default` pixels at the default font size grown to `font_size`, rounded to a whole pixel
/// so an edge never falls between two pixels.
fn scaled_at(at_default: f32, font_size: f32) -> f32 {
    (at_default * font_size::scale(font_size)).round()
}

/// The height of a control at `font_size`.
fn control_height_at(font_size: f32) -> f32 {
    scaled_at(CONTROL_HEIGHT, font_size)
}

/// The height of a bar at `font_size`: a control with space above and below it.
fn bar_height_at(font_size: f32) -> f32 {
    control_height_at(font_size) + 2. * BAR_PADDING_Y
}

/// The height of the toolbar at `font_size`: a bar, and never below `TOOLBAR_MINIMUM`.
fn toolbar_height_at(font_size: f32) -> f32 {
    bar_height_at(font_size).max(TOOLBAR_MINIMUM)
}

/// The height of a terminal's title row at `font_size`.
fn title_row_height_at(font_size: f32) -> f32 {
    control_height_at(font_size) + TITLE_ROW_EXTRA
}

/// Where macOS draws the close, minimize and zoom buttons at `font_size`: where the sidebar's
/// content starts, with their middle on the toolbar's middle.
fn window_buttons_position_at(font_size: f32) -> Point<Pixels> {
    let y = (toolbar_height_at(font_size) - WINDOW_BUTTON_SIZE) / 2.;
    point(px(WINDOW_BUTTONS_X), px(y))
}

/// The height of a bar under or over the preview's body: a control with space above and below
/// it, as the toolbar is.
pub(crate) fn bar_height(cx: &App) -> f32 {
    bar_height_at(font_size(cx))
}

/// The height of the toolbar.
pub(crate) fn toolbar_height(cx: &App) -> f32 {
    toolbar_height_at(font_size(cx))
}

/// Where macOS draws the close, minimize and zoom buttons at the toolbar's left end.
pub(crate) fn window_buttons_position(cx: &App) -> Point<Pixels> {
    window_buttons_position_at(font_size(cx))
}

/// The height of the row above a terminal's text with its mark and title. The Search row, at
/// the bottom of a terminal and under the Preview's title row, has the same height.
pub(crate) fn title_row_height(cx: &App) -> f32 {
    title_row_height_at(font_size(cx))
}

/// What lies between a terminal's share of the grid and its text. The window and the
/// terminal's view lay a terminal out by it, and the window measures a new shell's size by it,
/// so the first paint resizes nothing.
pub(crate) fn terminal_text_insets(cx: &App) -> TextInsets {
    TextInsets {
        gap: GAP,
        title_row: title_row_height(cx),
        padding: PADDING,
        padding_bottom: PADDING_BOTTOM,
    }
}

/// Picks the light or dark theme for an appearance. Returns whether the theme changed.
pub(crate) fn follow_appearance(appearance: WindowAppearance, cx: &mut App) -> bool {
    let dark = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    let changed = cx.try_global::<Dark>().is_none_or(|Dark(old)| *old != dark);
    if changed {
        cx.set_global(Dark(dark));
    }
    changed
}

/// The background of a selected entry on `base`: a little of the text color over it.
pub(crate) fn selection(theme: &Theme, base: Rgb) -> Hsla {
    hsla(mix(theme.foreground, base, SELECTION_STRENGTH))
}

/// `share` of the text color over the sheet's background, which is the focused terminal's.
pub(crate) fn text_mix(theme: &Theme, share: f32) -> Hsla {
    hsla(mix(theme.foreground, theme.terminal_background, share))
}

/// The background of selected text in a text field on `base`, the same as in a terminal.
pub(crate) fn selected_text(theme: &Theme, base: Rgb) -> Hsla {
    hsla(theme.selected_background(base, HIGHLIGHT_SHARE))
}

/// A key in two tones: the modifiers dim, and the last key in the text color at medium
/// weight, because the eye looks for the letter. Each modifier symbol on macOS has a gap after
/// it, so the symbols don't run together.
pub(crate) fn key_label(label: &KeyLabel, theme: &Theme, cx: &App) -> Div {
    let gap = px(scaled(KEY_SYMBOL_GAP, cx));
    div()
        .flex_none()
        .flex()
        .text_color(hsla(theme.dim))
        .child(SharedString::from(label.plain()))
        .children(
            label
                .symbols()
                .map(|symbol| div().mr(gap).child(SharedString::from(symbol))),
        )
        .child(
            div()
                .text_color(hsla(theme.foreground))
                .font_weight(KEY_WEIGHT)
                .child(SharedString::from(label.key())),
        )
}

/// The height of a character cell: a line of terminal text at the font size, in whole pixels.
pub(crate) fn character_height(cx: &App) -> Pixels {
    (px(font_size(cx)) * LINE_HEIGHT).round()
}

/// The width of a character cell: the advance of "m" in the one font at the font size.
pub(crate) fn character_width(window: &Window, cx: &App) -> Pixels {
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(&font(cx));
    text_system
        .advance(font_id, px(font_size(cx)), 'm')
        .map_or(px(FALLBACK_CHARACTER_CELL_WIDTH), |advance| advance.width)
}

/// How far each level of the file tree is indented: the box of an open folder's mark in the
/// one font at the font size, and `PART_GAP`. So a folder's children start their mark where
/// the folder's name starts, at every font size. A text element rounds its width up to a whole
/// pixel, so the mark's box is its advance rounded up.
pub(crate) fn sidebar_indent(window: &Window, cx: &App) -> f32 {
    text_box_width(OPEN_FOLDER_MARK, TEXT_WEIGHT, window, cx) + PART_GAP
}

/// The width of `text` in the one font at the font size and `weight`, as a text element draws
/// it.
pub(crate) fn text_width(text: &str, weight: FontWeight, window: &Window, cx: &App) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: Font { weight, ..font(cx) },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let layout = window
        .text_system()
        .layout_line(text, px(font_size(cx)), &[run], None);
    f32::from(layout.width)
}

/// The width of the box of a text element with `text`, which rounds `text_width` up to a whole
/// pixel (`docs/facts.md`, GPUI). A row of text elements is as wide as the sum of these.
pub(crate) fn text_box_width(text: &str, weight: FontWeight, window: &Window, cx: &App) -> f32 {
    text_width(text, weight, window, cx).ceil()
}

/// `text` cut at its end to fit in `width` with an ellipsis, as a text element with
/// `truncate` cuts it, which leaves out the spaces and punctuation before the ellipsis. The
/// caller decides that `text` needs the cut.
pub(crate) fn cut_text(text: &str, width: f32, cx: &App) -> SharedString {
    let run = TextRun {
        len: text.len(),
        font: font(cx),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let mut wrapper = cx.text_system().line_wrapper(font(cx), px(font_size(cx)));
    let (cut, _) = wrapper.truncate_line(
        SharedString::from(text.to_owned()),
        px(width),
        "…",
        &[run],
        TruncateFrom::End,
    );
    cut
}

/// The width of what `key_label` draws for `label`.
pub(crate) fn key_label_width(label: &KeyLabel, window: &Window, cx: &App) -> f32 {
    let width = |text: &str, weight| text_box_width(text, weight, window, cx);
    let symbols: f32 = label
        .symbols()
        .map(|symbol| width(symbol, TEXT_WEIGHT) + scaled(KEY_SYMBOL_GAP, cx))
        .sum();
    width(label.plain(), TEXT_WEIGHT) + symbols + width(label.key(), KEY_WEIGHT)
}

/// One of a few options in a row, such as "Light" and "Dark" in "Choose theme" or `on` and
/// `off` in the settings sheet: the current one in the text color and medium weight, and the
/// others dim.
pub(crate) fn option_label(is_current: bool, theme: &Theme) -> Div {
    let label = div().text_color(hsla(if is_current {
        theme.foreground
    } else {
        theme.dim
    }));
    if is_current {
        label.font_weight(CURRENT_OPTION_WEIGHT)
    } else {
        label
    }
}

/// The widths of a pill with `label` and `key`, as `pill` draws it.
pub(crate) fn pill_widths(
    label: &str,
    key: Option<&KeyLabel>,
    window: &Window,
    cx: &App,
) -> PillWidths {
    PillWidths {
        label: text_box_width(label, TEXT_WEIGHT, window, cx) + 2. * PILL_PADDING_X,
        key: key_width(key, window, cx),
    }
}

/// What `key` adds after the label of `action_label`, with the space before it, or zero
/// without a key.
pub(crate) fn key_width(key: Option<&KeyLabel>, window: &Window, cx: &App) -> f32 {
    key.map_or(0., |key| PART_GAP + key_label_width(key, window, cx))
}

/// A label in dim text with its key after it, which a click runs: the toolbar's "Commands"
/// label and the preview's actions.
pub(crate) fn action_label(
    label: impl IntoElement,
    key: Option<&KeyLabel>,
    theme: &Theme,
    cx: &App,
) -> Div {
    div()
        .flex_none()
        .flex()
        .gap(px(PART_GAP))
        .cursor_pointer()
        .text_color(hsla(theme.dim))
        .child(label)
        .children(key.map(|key| key_label(key, theme, cx)))
}

/// A pill of the preview or the toolbar, on the background of a selected entry on the focused
/// terminal's background, which the preview's sheet has.
pub(crate) fn pill(
    label: impl IntoElement,
    key: Option<&KeyLabel>,
    theme: &Theme,
    cx: &App,
) -> Div {
    pill_on(theme.terminal_background, label, key, theme, cx)
}

/// A pill of the settings sheet or of "Choose theme" in its place, on the background of a
/// selected entry in a box over the grid.
pub(crate) fn box_pill(
    label: impl IntoElement,
    key: Option<&KeyLabel>,
    theme: &Theme,
    cx: &App,
) -> Div {
    pill_on(theme.box_background, label, key, theme, cx)
}

/// `action_label` on the background of a selected entry on `base`, with the corner of an entry.
fn pill_on(
    base: Rgb,
    label: impl IntoElement,
    key: Option<&KeyLabel>,
    theme: &Theme,
    cx: &App,
) -> Div {
    action_label(label, key, theme, cx)
        .px(px(PILL_PADDING_X))
        .py(px(PILL_PADDING_Y))
        .rounded(px(ROW_CORNER))
        .bg(selection(theme, base))
}

/// `tooltip` with the look of a box over the grid and a pill's padding: the box color, the
/// corner and the shadows of a box, no line, and the one font at the font size
/// (`docs/design.md`, Look). Kit draws its tooltip in its own colors and sizes first.
pub(crate) fn tooltip<E: Styled>(tooltip: E, cx: &App) -> E {
    root_text(tooltip, cx)
        .bg(hsla(theme(cx).box_background))
        .rounded(px(CORNER_RADIUS))
        .shadow(box_shadows(&BOX_SHADOWS_DARK, &BOX_SHADOWS_LIGHT, cx))
        .border_0()
        .px(px(PILL_PADDING_X))
        .py(px(PILL_PADDING_Y))
        .m(px(TOOLTIP_MARGIN))
}

/// The box of the palette, the file search, the settings sheet, the context menu, a confirmation
/// and a dragged sidebar entry, which lie over the grid: the box color, the corner of a box and two shadows
/// under it. A dragged sidebar entry takes an entry's corner in place of the box's.
pub(crate) fn box_over_grid(cx: &App) -> Div {
    shadowed_box(&BOX_SHADOWS_DARK, &BOX_SHADOWS_LIGHT, cx)
}

/// The box of the problems with the config file, which lies over the bottom of the grid: the
/// box color, the corner of a box and one shadow under it.
pub(crate) fn problems_box(cx: &App) -> Div {
    shadowed_box(&PROBLEMS_SHADOW_DARK, &PROBLEMS_SHADOW_LIGHT, cx)
}

/// The preview's sheet over the grid: the focused terminal's background with the corner and
/// the shadows of a box over the grid.
pub(crate) fn sheet(cx: &App) -> Div {
    box_over_grid(cx).bg(hsla(theme(cx).terminal_background))
}

/// A box with the box color and shadows under it: `dark` in dark mode and `light` in light
/// mode. No line is drawn around it (`docs/design.md`, Look).
fn shadowed_box(dark: &[Shadow], light: &[Shadow], cx: &App) -> Div {
    div()
        .bg(hsla(theme(cx).box_background))
        .rounded(px(CORNER_RADIUS))
        .shadow(box_shadows(dark, light, cx))
}

/// The shadows under a box: `dark` in dark mode and `light` in light mode.
fn box_shadows(dark: &[Shadow], light: &[Shadow], cx: &App) -> Vec<BoxShadow> {
    let shadows = if is_dark(cx) { dark } else { light };
    shadows
        .iter()
        .map(|shadow| BoxShadow {
            color: gpui::black().opacity(shadow.opacity),
            offset: point(Pixels::ZERO, px(shadow.drop)),
            // GPUI takes the deviation of the blur, which is half of the blur as CSS counts it.
            blur_radius: px(shadow.blur / 2.),
            spread_radius: Pixels::ZERO,
            inset: false,
        })
        .collect()
}

/// A color of the theme as GPUI's color type.
pub(crate) fn hsla(rgb: Rgb) -> Hsla {
    Rgba {
        r: f32::from(rgb.r) / 255.,
        g: f32::from(rgb.g) / 255.,
        b: f32::from(rgb.b) / 255.,
        a: 1.,
    }
    .into()
}

#[cfg(test)]
mod tests;
