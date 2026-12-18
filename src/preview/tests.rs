//! Tests of what the preview decides to show and its header.

use std::path::Path;

use crate::git::{Area, Change};
use crate::sidebar::Target;

use super::*;

/// What the preview shows for the file at `path` that starts with `bytes`, in a folder without
/// files.
fn shown(path: &Path, bytes: &[u8]) -> Preview {
    of_file(path, bytes, |_| false)
}

#[test]
fn a_file_over_2_mb_or_50000_lines_is_too_large_to_show() {
    let too_large = Preview::Message("The file is too large to show.".into());
    let path = Path::new("big.txt");
    let bytes = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    assert_eq!(shown(path, &bytes), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES + 1);
    assert_eq!(shown(path, lines.as_bytes()), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES);
    assert!(matches!(
        shown(path, lines.as_bytes()),
        Preview::Text { .. }
    ));
}

#[test]
fn a_change_without_a_diff_gets_a_message() {
    assert_eq!(
        of_diff(String::new()),
        Preview::Message("Git shows no differences for this file.".into())
    );
}

#[test]
fn the_header_names_a_file_and_its_folder_inside_the_root() {
    let target = Target::File("/repo/src/grid/mod.rs".into());
    let header = Header::of(&target, Path::new("/repo"));
    assert_eq!(header.path, Path::new("/repo/src/grid/mod.rs"));
    assert_eq!(header.name, "mod.rs");
    assert_eq!(header.folder, "src/grid");
}

#[test]
fn the_header_of_a_change_joins_its_path_to_the_root() {
    let change = Change {
        area: Area::Unstaged,
        path: "README.md".into(),
        status: 'M',
        from: None,
        lines: None,
    };
    let header = Header::of(&Target::Change(change), Path::new("/repo"));
    assert_eq!(header.path, Path::new("/repo/README.md"));
    assert_eq!(header.name, "README.md");
    assert_eq!(header.folder, "");
}

#[test]
fn a_file_outside_the_root_shows_its_whole_folder() {
    let header = Header::of(&Target::File("/notes/today.md".into()), Path::new("/repo"));
    assert_eq!(header.folder, "/notes");
}

#[test]
fn a_file_ending_in_md_or_markdown_in_any_case_renders() {
    for name in [
        "README.md",
        "notes.MD",
        "guide.markdown",
        "a/b/Changes.Markdown",
    ] {
        assert_eq!(
            shown(Path::new(name), b"# Title\n"),
            Preview::Markdown {
                text: "# Title\n".into(),
                images: Images::default(),
            },
            "{name}"
        );
    }
}

#[test]
fn mdx_and_a_file_without_an_extension_stay_source() {
    for name in ["page.mdx", "README", "md"] {
        assert!(
            matches!(shown(Path::new(name), b"# Title\n"), Preview::Text { .. }),
            "{name}"
        );
    }
}

#[test]
fn a_markdown_file_over_the_limits_is_too_large_to_show() {
    let too_large = Preview::Message("The file is too large to show.".into());
    let path = Path::new("big.md");
    let bytes = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    assert_eq!(shown(path, &bytes), too_large);
    let lines = "a\n".repeat(MAX_TEXT_LINES + 1);
    assert_eq!(shown(path, lines.as_bytes()), too_large);
}

#[test]
fn the_switch_turns_rendered_markdown_into_source_and_back() {
    assert_eq!(MarkdownForm::Rendered.switched(), MarkdownForm::Source);
    assert_eq!(MarkdownForm::Source.switched(), MarkdownForm::Rendered);
}

#[test]
fn the_switch_has_a_segment_for_each_form_and_raises_the_one_shown() {
    let segments = |switch: Switch| {
        switch
            .segments()
            .map(|segment| (segment.label, segment.current))
    };
    assert_eq!(
        segments(Switch::Markdown(MarkdownForm::Rendered)),
        [("Rendered", true), ("Source", false)]
    );
    assert_eq!(
        segments(Switch::Markdown(MarkdownForm::Source)),
        [("Rendered", false), ("Source", true)]
    );
    assert_eq!(
        segments(Switch::Diff(DiffForm::Unified)),
        [("Unified", true), ("Side by side", false)]
    );
    assert_eq!(
        segments(Switch::Diff(DiffForm::SideBySide)),
        [("Unified", false), ("Side by side", true)]
    );
}

#[test]
fn a_click_on_a_segment_shows_its_form_whatever_the_preview_shows_when_the_click_comes() {
    let rendered = Switch::Markdown(MarkdownForm::Rendered);
    let source = Switch::Markdown(MarkdownForm::Source);
    let [on_rendered, on_source] = rendered.segments().map(|segment| segment.form);
    assert_eq!((on_rendered, on_source), (rendered, source));
    assert_eq!(rendered.to(on_source), Some(source));
    assert_eq!(source.to(on_source), None);
    assert_eq!(source.to(on_rendered), Some(rendered));

    let unified = Switch::Diff(DiffForm::Unified);
    let side_by_side = Switch::Diff(DiffForm::SideBySide);
    let [on_unified, on_side_by_side] = side_by_side.segments().map(|segment| segment.form);
    assert_eq!((on_unified, on_side_by_side), (unified, side_by_side));
    assert_eq!(unified.to(on_side_by_side), Some(side_by_side));
    assert_eq!(side_by_side.to(on_side_by_side), None);
    // A segment of the Markdown switch does nothing to a diff that replaced the file.
    assert_eq!(unified.to(on_source), None);
}

/// The room of a grid 1556 pixels wide, less 28 at each side, whose sheet has a body 600
/// pixels high with 12 at each side, and a usual width of 700.
const ROOM: SheetRoom = SheetRoom {
    usual: 700.,
    widest: 1500.,
    body_height: 600.,
    body_padding: 12.,
};

/// An image of `width` by `height` pixels, which the sheet fits.
fn image(width: f32, height: f32) -> SheetFit {
    SheetFit::Image(ImageSize { width, height })
}

#[test]
fn an_image_before_its_decode_and_every_other_preview_get_the_usual_sheet() {
    assert_eq!(ROOM.sheet_width(SheetFit::Usual), 700.);
}

#[test]
fn an_image_no_wider_than_the_usual_body_gets_the_usual_sheet() {
    // A sheet of 700 pixels with 12 at each side has a body of 676.
    assert_eq!(ROOM.sheet_width(image(48., 32.)), 700.);
    assert_eq!(ROOM.sheet_width(image(676., 40.)), 700.);
}

#[test]
fn a_wider_image_widens_the_sheet_to_its_width_and_the_bodys_padding() {
    assert_eq!(ROOM.sheet_width(image(677., 40.)), 701.);
    assert_eq!(ROOM.sheet_width(image(1000., 40.)), 1024.);
}

#[test]
fn an_image_wider_than_the_widest_body_gets_the_widest_sheet() {
    assert_eq!(ROOM.sheet_width(image(2400., 40.)), 1500.);
}

#[test]
fn a_wide_image_taller_than_the_body_gets_a_sheet_as_wide_as_it_is_drawn() {
    // Scaled down to the body's 600 pixels of height, 2000 by 1000 is drawn 1200 wide.
    assert_eq!(ROOM.sheet_width(image(2000., 1000.)), 1224.);
    // 3000 by 1000 is drawn 1800 wide at that height, which the widest body cuts to 1476.
    assert_eq!(ROOM.sheet_width(image(3000., 1000.)), 1500.);
}

#[test]
fn a_tall_image_drawn_narrower_than_the_usual_body_gets_the_usual_sheet() {
    // 1000 by 2000 is drawn 300 wide at the body's height.
    assert_eq!(ROOM.sheet_width(image(1000., 2000.)), 700.);
}

#[test]
fn a_side_by_side_diff_gets_the_widest_sheet() {
    assert_eq!(ROOM.sheet_width(SheetFit::Grid), 1500.);
    let narrow = SheetRoom {
        widest: 544.,
        ..ROOM
    };
    assert_eq!(narrow.sheet_width(SheetFit::Grid), 544.);
}

#[test]
fn a_grid_narrower_than_the_usual_sheet_gets_a_sheet_24_pixels_from_each_side() {
    let room = SheetRoom {
        widest: 544.,
        ..ROOM
    };
    assert_eq!(room.sheet_width(SheetFit::Usual), 544.);
    assert_eq!(room.sheet_width(image(48., 32.)), 544.);
    assert_eq!(room.sheet_width(image(2400., 40.)), 544.);
}

#[test]
fn an_image_without_pixels_gets_the_usual_sheet() {
    for (width, height) in [(0., 0.), (900., 0.), (0., 900.)] {
        assert_eq!(
            ROOM.sheet_width(image(width, height)),
            700.,
            "{width} by {height}"
        );
    }
}

#[test]
fn an_svg_is_drawn_at_its_decode_divided_by_gpuis_scale_for_svgs() {
    let svg = ImageSize::drawn(Path::new("drawing.SVG"), 640, 80, 2.);
    assert_eq!(
        svg,
        ImageSize {
            width: 320.,
            height: 40.
        }
    );
    let png = ImageSize::drawn(Path::new("shot.png"), 640, 80, 2.);
    assert_eq!(
        png,
        ImageSize {
            width: 640.,
            height: 80.
        }
    );
}

#[test]
fn only_an_image_has_an_image_path() {
    assert_eq!(
        Preview::Image("shot.png".into()).image_path(),
        Some(Path::new("shot.png"))
    );
    let long_line = "a".repeat(400);
    let previews = [
        Preview::Text {
            text: long_line.clone(),
            language: "txt".into(),
        },
        shown(Path::new("a.md"), long_line.as_bytes()),
        Preview::Diff(format!("+{long_line}\n")),
        Preview::Message(long_line),
    ];
    for preview in previews {
        assert_eq!(preview.image_path(), None, "{preview:?}");
    }
}

/// The width of the footer's buttons in each form: 300 with keys, 200 without and 150 with
/// "Copy path" as its icon.
fn footer_width(fit: FooterFit) -> f32 {
    match fit {
        FooterFit::Keys => 300.,
        FooterFit::Labels => 200.,
        FooterFit::CopyPathIcon => 150.,
    }
}

#[test]
fn the_footer_drops_the_keys_first_and_then_the_label_of_copy_path() {
    let fit = |room| footer_fit(room, footer_width);
    assert_eq!(fit(400.), FooterFit::Keys);
    assert_eq!(fit(300.), FooterFit::Keys);
    assert_eq!(fit(299.), FooterFit::Labels);
    assert_eq!(fit(200.), FooterFit::Labels);
    assert_eq!(fit(199.), FooterFit::CopyPathIcon);
    assert_eq!(fit(150.), FooterFit::CopyPathIcon);
}

#[test]
fn a_footer_too_narrow_for_every_form_shows_the_narrowest() {
    assert_eq!(footer_fit(100., footer_width), FooterFit::CopyPathIcon);
}

#[test]
fn the_preview_marks_the_line_that_a_link_names() {
    // Rows count from 0 and lines from 1.
    assert_eq!(marked_row("a\nb\nc\n", 2), 1);
    assert_eq!(marked_row("a\nb\nc\n", 3), 2);
}

#[test]
fn a_line_past_the_end_marks_the_last_line_of_the_file() {
    // The empty text after the last line break is no line of the file.
    assert_eq!(marked_row("a\nb\nc\n", 4), 2);
    assert_eq!(marked_row("a\nb\nc", 99), 2);
    assert_eq!(marked_row("", 5), 0);
}

#[test]
fn line_0_marks_the_first_line() {
    assert_eq!(marked_row("a\nb\n", 0), 0);
}

#[test]
fn the_marked_row_sits_a_third_of_the_way_down_the_body() {
    // A row 900 pixels down the text, in a body 300 pixels high, sits 100 pixels down.
    assert_eq!(marked_row_scroll(900., 300.), -800.);
}

#[test]
fn a_marked_row_near_the_top_leaves_the_text_at_its_top() {
    assert_eq!(marked_row_scroll(60., 300.), 0.);
}

#[test]
fn markdown_opens_rendered_and_as_source_when_a_link_names_a_line() {
    use crate::position::Position;
    assert_eq!(MarkdownForm::opening(None), MarkdownForm::Rendered);
    let at = Position {
        line: 3,
        column: None,
    };
    assert_eq!(MarkdownForm::opening(Some(at)), MarkdownForm::Source);
}

#[test]
fn find_on_rendered_markdown_shows_the_source_before_it_opens_the_search_row() {
    assert_eq!(
        find(Some(MarkdownForm::Rendered), None),
        Find::OpenRowOnSource
    );
}

#[test]
fn find_on_a_text_or_the_source_of_a_markdown_file_opens_the_search_row() {
    assert_eq!(find(None, Some(Search::Closed)), Find::OpenRow);
    assert_eq!(
        find(Some(MarkdownForm::Source), Some(Search::Closed)),
        Find::OpenRow
    );
}

#[test]
fn find_with_the_search_row_open_selects_its_query() {
    assert_eq!(find(None, Some(Search::Open)), Find::SelectQuery);
    assert_eq!(
        find(Some(MarkdownForm::Source), Some(Search::Open)),
        Find::SelectQuery
    );
}

#[test]
fn find_on_a_preview_without_text_does_nothing() {
    assert_eq!(find(None, None), Find::Nothing);
}

#[test]
fn esc_closes_the_search_row_before_the_preview() {
    assert_eq!(close(Some(Search::Open)), Close::SearchRow);
}

#[test]
fn esc_closes_the_preview_when_no_search_row_is_open() {
    assert_eq!(close(Some(Search::Closed)), Close::Preview);
    assert_eq!(close(None), Close::Preview);
}

/// A text file with `text`.
fn text(text: &str) -> Preview {
    shown(Path::new("a.txt"), text.as_bytes())
}

/// A Markdown file with `text`.
fn markdown(text: &str) -> Preview {
    shown(Path::new("a.md"), text.as_bytes())
}

/// What the preview shows once its file is deleted.
fn deleted() -> Preview {
    of_missing(Path::new("a"), Path::new(""), Load::Reload)
}

/// What a reload does to the body of a preview that showed `before`, with a Markdown file as
/// Rendered Markdown.
fn reloaded(before: &Preview, now: &Preview) -> BodyChange {
    reload(Some(before), now, MarkdownForm::Rendered)
}

#[test]
fn a_reload_that_reads_the_same_changes_nothing() {
    let diff = Preview::Diff("+a\n".into());
    for preview in [text("a"), markdown("a"), diff, deleted()] {
        assert_eq!(reloaded(&preview, &preview), BodyChange::Nothing);
    }
}

#[test]
fn a_changed_text_and_a_changed_source_give_the_editor_new_text() {
    assert_eq!(reloaded(&text("a"), &text("b")), BodyChange::Text);
    assert_eq!(
        reload(Some(&markdown("a")), &markdown("b"), MarkdownForm::Source),
        BodyChange::Text
    );
}

#[test]
fn a_reload_of_anything_else_makes_another_view() {
    let diff = |line: &str| Preview::Diff(format!("+{line}\n"));
    for (before, now) in [
        (markdown("a"), markdown("b")),
        (diff("a"), diff("b")),
        (text("a"), deleted()),
        (deleted(), text("a")),
        (deleted(), Preview::Image("a.png".into())),
    ] {
        assert_eq!(
            reloaded(&before, &now),
            BodyChange::View,
            "{before:?} {now:?}"
        );
    }
}

#[test]
fn a_file_that_changes_before_the_preview_has_loaded_makes_a_view() {
    assert_eq!(
        reload(None, &text("a"), MarkdownForm::Rendered),
        BodyChange::View
    );
}

#[test]
fn an_image_that_is_read_again_or_is_gone_drops_its_decode() {
    let image = Preview::Image("shot.png".into());
    let read_again = BodyChange::Image("shot.png".into());
    assert_eq!(reloaded(&image, &image), read_again);
    assert_eq!(reloaded(&image, &deleted()), read_again);
}

/// A grid of `grid_width` without the panel, at font size 12 in the test text system.
fn panel_room(grid_width: f32) -> PanelRoom {
    PanelRoom {
        grid_width,
        spacing: 8.,
        character: 7.2,
        default: 400.,
    }
}

#[test]
fn the_preview_shows_beside_the_grid_unless_the_grid_beside_it_would_be_narrower_than_the_panel() {
    // Beside the panel the grid loses the panel and the space before it, 408 pixels.
    assert_eq!(panel_room(808.).shown(Place::Beside), Place::Beside);
    assert_eq!(panel_room(807.).shown(Place::Beside), Place::Over);
    assert_eq!(panel_room(2000.).shown(Place::Over), Place::Over);
    assert_eq!(panel_room(100.).shown(Place::Over), Place::Over);
}

#[test]
fn the_panel_has_its_saved_width_in_characters_between_the_default_and_the_grid_beside_it() {
    let room = panel_room(1600.);
    assert_eq!(room.width(None), 400.);
    assert_eq!(room.width(Some(60)), 432.);
    assert_eq!(room.width(Some(40)), 400.);
    // The grid beside the widest panel is as wide as the panel: (1600 - 8) / 2.
    assert_eq!(room.width(Some(200)), 796.);
    // A narrower window narrows a dragged panel, down to the default.
    assert_eq!(panel_room(1000.).width(Some(60)), 432.);
    assert_eq!(panel_room(860.).width(Some(60)), 426.);
}

#[test]
fn a_drag_of_the_panels_edge_sets_whole_characters_between_the_default_and_the_grid_beside_it() {
    let room = panel_room(1600.);
    assert_eq!(room.dragged(432.), 60);
    assert_eq!(room.dragged(435.), 60);
    // 400 pixels are 55.6 characters.
    assert_eq!(room.dragged(0.), 56);
    // 796 pixels hold 110.6 characters.
    assert_eq!(room.dragged(2000.), 110);
}

#[test]
fn only_a_preview_beside_the_grid_that_shows_over_it_goes_over_the_grid() {
    assert!(Place::Beside.goes_over(Place::Over));
    assert!(!Place::Over.goes_over(Place::Over));
    assert!(!Place::Beside.goes_over(Place::Beside));
    assert!(!Place::Over.goes_over(Place::Beside));
}

#[test]
fn a_move_takes_the_preview_to_the_other_place() {
    assert_eq!(Place::Over.moved(), Place::Beside);
    assert_eq!(Place::Beside.moved(), Place::Over);
    assert_eq!(Place::default(), Place::Over);
}
