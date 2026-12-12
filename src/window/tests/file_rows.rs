//! A long file name and a long folder in the rows of the file search and the headings of the
//! search in files, in screenshots (`docs/design.md`, Find a file and Search in files). Each
//! test takes the four looks of the details audit: light and dark, at font size 12 and 16.

use gpui::{Font, FontWeight, Hsla, TextRun, TruncateFrom};

use super::*;
use crate::actions::{FindFile, SearchInFiles};
use crate::colors::Theme;
use crate::look::{self, NAME_FOLDER_GAP, ROW_GAP, ROW_HEIGHT, ROW_PADDING};

/// Light and dark, at the default font size and at 16, a change of 4.
const LOOKS: [(bool, i32); 4] = [(false, 0), (true, 0), (false, 4), (true, 4)];

/// How far a pixel's channels lie from the background's, summed, for it to count as ink.
const INK: u32 = 150;

/// A name wider than any box over the grid. GPUI drops the punctuation before the ellipsis of
/// a cut text, so the name has none where a box can cut it, and the cut is a whole number of
/// characters.
const LONG_NAME: &str =
    "AFileWithAnEvenLongerNameThatGoesPastTheRightEdgeOfTheFileSearchBoxForSureAndThenSomeMore.txt";

/// A file in a folder wider than any box over the grid. Its start is the same as that of
/// other deep folders, and its end names the folder that holds the file.
const DEEP_FILE: &str = "packages/a-long-folder-name-for-the-toolbar/another-deeper-folder-inside-it/and-one-more-level-here/inner2.txt";

/// A window of 1100 by 500 logical pixels in `folder` for screenshots, as wide as the audit's,
/// with the sidebar hidden. A box over the grid fits in it at font size 16.
fn wide_window(folder: &Path) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    open_headless(
        folder,
        size(px(1100.), px(500.)),
        RutaWindow::without_sidebar,
    )
}

/// A screenshot window with the file search or the search in files open on a query, and what
/// it found.
struct Shown {
    cx: HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
}

impl Shown {
    /// The file search in a repo with `files`, open on `query`, with one file found.
    fn file_search(name: &str, files: &[(&str, &str)], query: &str) -> Shown {
        let repo = testing::repo(name, files);
        let (mut cx, window) = wide_window(&repo);
        dispatch(&mut cx, window, FindFile);
        type_field(&mut cx, window, query);
        wait_until(
            "the file search finds the file",
            &mut cx,
            window,
            |this, cx| {
                this.file_search()
                    .is_some_and(|view| view.read(cx).search().matches().len() == 1)
            },
        );
        Shown { cx, window }
    }

    /// The search in files in a repo with `files`, open on `query`, with one line found in one
    /// file.
    fn search_in_files(name: &str, files: &[(&str, &str)], query: &str) -> Shown {
        let repo = testing::repo(name, files);
        let (mut cx, window) = wide_window(&repo);
        dispatch(&mut cx, window, SearchInFiles);
        type_field(&mut cx, window, query);
        wait_until("the search finds the line", &mut cx, window, |this, cx| {
            this.search_in_files()
                .is_some_and(|view| view.read(cx).search().rows().count() == 2)
        });
        Shown { cx, window }
    }

    /// Switches to a look and takes a screenshot of it, which `name` dumps.
    fn shot(&mut self, (dark, change): (bool, i32), name: &str) -> Shot {
        follow_appearance(&mut self.cx, self.window, appearance(dark));
        self.cx
            .update(|cx| settings::set_font_size_change(change, cx));
        repaint(&mut self.cx, self.window);
        let image = screenshot(&mut self.cx, self.window);
        dump(&image, name);
        let theme = self.cx.update(|cx| look::theme(cx).clone());
        let row_height = self.cx.update(|cx| look::scaled(ROW_HEIGHT, cx));
        let character = self.text_width("m", FontWeight::NORMAL);
        Shot {
            image,
            theme,
            row_height,
            character,
        }
    }

    /// The width of `text` at the current font size, in logical pixels.
    fn text_width(&mut self, text: &str, weight: FontWeight) -> f32 {
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                look::text_width(text, weight, window, cx)
            })
            .unwrap()
    }

    /// The width of the box that GPUI lays `text` out in. A text element rounds its width up
    /// to whole logical pixels.
    fn box_width(&mut self, text: &str, weight: FontWeight) -> f32 {
        self.text_width(text, weight).ceil()
    }

    /// The width of `text` once a text element `width` wide cuts it at its end, with GPUI's
    /// own rule for the cut rather than a count of monospace characters.
    fn cut_width(&mut self, text: &str, width: f32, weight: FontWeight) -> f32 {
        let cut = self.cx.update(|cx| {
            let font = Font {
                weight,
                ..look::font(cx)
            };
            let run = TextRun {
                len: text.len(),
                font: font.clone(),
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let mut wrapper = cx.text_system().line_wrapper(font, px(look::font_size(cx)));
            let (cut, _) =
                wrapper.truncate_line(text.into(), px(width), "…", &[run], TruncateFrom::End);
            cut
        });
        self.text_width(&cut, weight)
    }
}

/// A screenshot of one look, with the sizes of that look in logical pixels.
struct Shot {
    image: RgbaImage,
    theme: Theme,
    row_height: f32,
    character: f32,
}

/// An end of a text: its start or its end.
#[derive(Clone, Copy)]
enum End {
    Start,
    End,
}

impl Shot {
    /// The selected row's fill.
    fn fill(&self) -> Rgb {
        rgb(look::selection(&self.theme, self.theme.box_background))
    }

    /// Whether the device pixel at `x` and `y` is within a step of rounding of `color`.
    fn is(&self, x: u32, y: u32, color: Rgb) -> bool {
        let [red, green, blue, _] = self.image.get_pixel(x, y).0;
        let pixel = Rgb {
            r: red,
            g: green,
            b: blue,
        };
        distance(pixel, color) <= 6
    }

    fn is_fill(&self, x: u32, y: u32) -> bool {
        self.is(x, y, self.fill())
    }

    /// The longest run of the fill on the line of device pixels at `y`.
    fn longest_run(&self, y: u32) -> Range<u32> {
        let mut best = 0..0;
        let mut x = 0;
        while x < self.image.width() {
            let start = x;
            while x < self.image.width() && self.is_fill(x, y) {
                x += 1;
            }
            if x - start > best.end - best.start {
                best = start..x;
            }
            x += 1;
        }
        best
    }

    /// The selected row, as ranges of x and y in logical pixels. Above and below its text,
    /// each line of the row is one run of its fill from edge to edge, with the box's
    /// background past both ends, and these two margins are the bands of lines with the
    /// widest such run. A line of the text has a shorter run right of the text, and a shadow
    /// over a white terminal can have the fill's color, but not the box's background beside
    /// it.
    fn selected_row(&self) -> (Range<f32>, Range<f32>) {
        let runs: Vec<Range<u32>> = (0..self.image.height())
            .map(|y| self.longest_run(y))
            .collect();
        let same = |a: &Range<u32>, b: &Range<u32>| {
            a.start.abs_diff(b.start) <= 2 && a.end.abs_diff(b.end) <= 2
        };
        let mut bands = Vec::new();
        let mut y = 0;
        while y < runs.len() {
            let start = y;
            while y < runs.len() && same(&runs[y], &runs[start]) {
                y += 1;
            }
            bands.push(start..y);
        }
        // The row lies on the box, so a step past either end of its run is the box's
        // background.
        let on_box = |x: u32, y: usize| self.is(x, y as u32, self.theme.box_background);
        let band = bands
            .into_iter()
            .filter(|band| {
                let run = &runs[band.start];
                band.len() >= 6
                    && run.start >= 2
                    && on_box(run.start - 2, band.start)
                    && on_box(run.end + 1, band.start)
            })
            .max_by_key(|band| runs[band.start].len())
            .unwrap();
        let run = runs[band.start].clone();
        // A column in the row's left padding, past its corners and before its text, is fill
        // from the row's top to its bottom.
        let column = run.start + ((ROW_PADDING - 1.) * SCALE) as u32;
        let mut top = band.start as u32;
        while self.is_fill(column, top - 1) {
            top -= 1;
        }
        let mut bottom = band.start as u32;
        while self.is_fill(column, bottom) {
            bottom += 1;
        }
        let logical = |value: u32| value as f32 / SCALE;
        (
            logical(run.start)..logical(run.end),
            logical(top)..logical(bottom),
        )
    }

    /// The heading of the search in files above the selected line, as ranges of x and y in
    /// logical pixels, and where its count of matching lines starts, given the width of the
    /// count's box.
    fn heading(&self, count_width: f32) -> (Range<f32>, Range<f32>, f32) {
        let (xs, line) = self.selected_row();
        let ys = line.start - self.row_height..line.start;
        let count = xs.end - ROW_PADDING - count_width;
        (xs, ys, count)
    }

    /// Whether a pixel in a rectangle given in logical pixels lies far from `background`.
    fn has_ink(&self, xs: Range<f32>, ys: Range<f32>, background: Rgb) -> bool {
        area_has(&self.image, xs, ys, |pixel| {
            distance(pixel, background) > INK
        })
    }

    /// Whether the text drawn on `background` in a rectangle given in logical pixels ends
    /// where a text cut to the rectangle's width ends, `cut` past the rectangle's start. A file
    /// at the root has no folder, so its name has all the room.
    fn fills(&self, xs: Range<f32>, ys: Range<f32>, background: Rgb, cut: f32) -> bool {
        let ink = |pixel| distance(pixel, background) > INK;
        let (columns, _) = extent_where(&self.image, xs.start..xs.end + self.character, ys, ink);
        let right = columns.end as f32 / SCALE;
        let cut = xs.start + cut;
        (cut - self.character / 2.0..cut + 0.5).contains(&right)
    }

    /// Whether the half character at one end of the text drawn on `background` in a rectangle
    /// given in logical pixels is an ellipsis. The dots of an ellipsis sit on the baseline, so
    /// they hold ink only low in the text's height, where a letter reaches higher.
    fn ellipsis_at(&self, end: End, xs: Range<f32>, ys: Range<f32>, background: Rgb) -> bool {
        let ink = |pixel| distance(pixel, background) > INK;
        let (columns, rows) = extent_where(&self.image, xs, ys.clone(), ink);
        let (left, right) = (columns.start as f32 / SCALE, columns.end as f32 / SCALE);
        let half = self.character / 2.;
        let xs = match end {
            End::Start => left..left + half,
            End::End => right - half..right,
        };
        let (_, dots) = extent_where(&self.image, xs, ys, ink);
        let text_height = rows.end - rows.start;
        let middle = rows.start + text_height / 2;
        (dots.end - dots.start) * 4 <= text_height && dots.start > middle
    }
}

fn distance(pixel: Rgb, color: Rgb) -> u32 {
    u32::from(pixel.r.abs_diff(color.r))
        + u32::from(pixel.g.abs_diff(color.g))
        + u32::from(pixel.b.abs_diff(color.b))
}

#[test]
fn a_long_name_in_the_file_search_ends_in_an_ellipsis_inside_its_row() {
    let mut shown = Shown::file_search(
        "shot-file-search-long-name",
        &[(LONG_NAME, "searchword long name\n")],
        "Even",
    );
    for (index, look) in LOOKS.into_iter().enumerate() {
        let shot = shown.shot(look, &format!("file-search-long-name-{index}"));
        let (xs, ys) = shot.selected_row();
        let padding = xs.end - ROW_PADDING + 1.0..xs.end;
        assert!(
            !shot.has_ink(padding, ys.clone(), shot.fill()),
            "the name runs into the row's padding in the look {look:?}"
        );
        let text = xs.start + ROW_PADDING..xs.end - ROW_PADDING;
        let cut = shown.cut_width(LONG_NAME, text.end - text.start, FontWeight::NORMAL);
        assert!(
            shot.fills(text.clone(), ys.clone(), shot.fill(), cut),
            "the name leaves room for a folder in the look {look:?}"
        );
        assert!(
            shot.ellipsis_at(End::End, text, ys, shot.fill()),
            "the name ends in no ellipsis in the look {look:?}"
        );
    }
}

#[test]
fn a_long_name_in_a_heading_of_the_search_in_files_ends_in_an_ellipsis_before_its_count() {
    let mut shown = Shown::search_in_files(
        "shot-search-in-files-long-name",
        &[(LONG_NAME, "searchword long name\n")],
        "searchword",
    );
    for (index, look) in LOOKS.into_iter().enumerate() {
        let shot = shown.shot(look, &format!("search-in-files-long-name-{index}"));
        let (xs, ys, count) = shot.heading(shown.box_width("1", FontWeight::NORMAL));
        let background = shot.theme.box_background;
        let name_end = count - ROW_GAP;
        assert!(
            !shot.has_ink(name_end + 1.0..count - 1., ys.clone(), background),
            "the name runs into its count in the look {look:?}"
        );
        let name = xs.start + ROW_PADDING..name_end;
        let cut = shown.cut_width(LONG_NAME, name.end - name.start, FontWeight::MEDIUM);
        assert!(
            shot.fills(name.clone(), ys.clone(), background, cut),
            "the name leaves room for a folder in the look {look:?}"
        );
        assert!(
            shot.ellipsis_at(End::End, name, ys, background),
            "the name ends in no ellipsis in the look {look:?}"
        );
    }
}

#[test]
fn a_long_folder_in_the_file_search_starts_with_an_ellipsis() {
    let mut shown = Shown::file_search(
        "shot-file-search-long-folder",
        &[(DEEP_FILE, "searchword deep\n")],
        "inner",
    );
    for (index, look) in LOOKS.into_iter().enumerate() {
        let shot = shown.shot(look, &format!("file-search-long-folder-{index}"));
        let name = shown.text_width("inner2.txt", FontWeight::NORMAL);
        let (xs, ys) = shot.selected_row();
        let folder = xs.start + ROW_PADDING + name + ROW_GAP..xs.end - ROW_PADDING;
        let ellipsis_at = |end| shot.ellipsis_at(end, folder.clone(), ys.clone(), shot.fill());
        assert!(
            ellipsis_at(End::Start) && !ellipsis_at(End::End),
            "the folder doesn't start with an ellipsis in the look {look:?}"
        );
    }
}

#[test]
fn a_long_folder_in_a_heading_of_the_search_in_files_starts_with_an_ellipsis() {
    let mut shown = Shown::search_in_files(
        "shot-search-in-files-long-folder",
        &[(DEEP_FILE, "searchword deep\n")],
        "searchword",
    );
    for (index, look) in LOOKS.into_iter().enumerate() {
        let shot = shown.shot(look, &format!("search-in-files-long-folder-{index}"));
        let name = shown.text_width("inner2.txt", FontWeight::MEDIUM);
        let (xs, ys, count) = shot.heading(shown.box_width("1", FontWeight::NORMAL));
        let folder = xs.start + ROW_PADDING + name + NAME_FOLDER_GAP..count - ROW_GAP;
        let background = shot.theme.box_background;
        let ellipsis_at = |end| shot.ellipsis_at(end, folder.clone(), ys.clone(), background);
        assert!(
            ellipsis_at(End::Start) && !ellipsis_at(End::End),
            "the folder doesn't start with an ellipsis in the look {look:?}"
        );
    }
}
