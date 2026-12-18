//! The rename field and the queries of the palette and the file search, which edit as a
//! system text field does (`docs/design.md`, section "Keyboard").

use gpui::{ClipboardItem, Entity, EntityInputHandler, Modifiers, MouseButton, TestAppContext};
use gpui_kit::component::input::InputState;

use super::*;
use std::cell::Cell;
use std::rc::Rc;

use crate::actions::{Copy, NewWindow, Paste, RenameTerminal};

/// One of the three text fields.
#[derive(Clone, Copy, Debug)]
enum Field {
    Rename,
    Palette,
    FileSearch,
}

const FIELDS: [Field; 3] = [Field::Rename, Field::Palette, Field::FileSearch];

/// Opens `field` in the window.
fn open_field(field: Field, cx: &mut VisualTestContext) {
    match field {
        Field::Rename => cx.dispatch_action(RenameTerminal),
        Field::Palette => cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p")),
        Field::FileSearch => cx.simulate_keystrokes(&crate::test_keys("cmd-p")),
    }
}

/// The text of `field`, or `None` while it is closed. The queries are read from the palette
/// and the file search, which rank with them.
fn field_text(
    field: Field,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| match field {
            Field::Rename => this
                .rename_input(cx)
                .map(|input| input.read(cx).value().to_string()),
            Field::Palette => this
                .palette()
                .map(|view| view.read(cx).palette().query().to_string()),
            Field::FileSearch => this
                .file_search()
                .map(|view| view.read(cx).search().query().to_string()),
        })
        .unwrap()
}

/// Kit's field in `field`, which the tests hand what an input method hands it.
fn field_input(
    field: Field,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Entity<InputState> {
    window
        .read_with(cx, |this, cx| match field {
            Field::Rename => this.rename_input(cx),
            Field::Palette => this
                .palette()
                .map(|view| view.read(cx).query().input().clone()),
            Field::FileSearch => this
                .file_search()
                .map(|view| view.read(cx).query().input().clone()),
        })
        .unwrap()
        .unwrap_or_else(|| panic!("{field:?} is closed"))
}

/// The text of each field after `keys`, typed into the field just after it opens. Esc closes
/// each field before the next one opens.
fn edited(name: &str, keys: &str, cx: &mut TestAppContext) -> Vec<String> {
    let (window, mut cx) = open(&testing::folder(name), cx);
    FIELDS
        .into_iter()
        .map(|field| {
            open_field(field, &mut cx);
            cx.simulate_keystrokes(keys);
            let text = field_text(field, &window, &mut cx)
                .unwrap_or_else(|| panic!("{field:?} closed after {keys}"));
            cx.simulate_keystrokes("escape");
            assert_eq!(field_text(field, &window, &mut cx), None, "{field:?}");
            text
        })
        .collect()
}

/// Lets the window draw the open field, as it has before a person reaches the menu bar. An
/// event draws a window whose content changed.
fn draw(cx: &mut VisualTestContext) {
    cx.simulate_modifiers_change(Modifiers::default());
}

/// Checks that `keys` leave `expected` in each field.
fn assert_edits(name: &str, keys: &str, expected: &str, cx: &mut TestAppContext) {
    assert_eq!(edited(name, keys, cx), [expected; 3], "{keys}");
}

#[gpui::test]
fn a_rename_opens_with_its_text_selected_and_typing_replaces_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-selected"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    type_line("api", &mut cx);
    assert_eq!(title(&window, id, &mut cx), "api");

    cx.dispatch_action(RenameTerminal);
    assert_eq!(
        field_text(Field::Rename, &window, &mut cx).as_deref(),
        Some("api")
    );
    type_line("web", &mut cx);
    assert_eq!(title(&window, id, &mut cx), "web");
}

#[gpui::test]
fn escape_cancels_a_rename_and_the_keyboard_returns_to_the_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-escape"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    cx.simulate_keystrokes("a p i escape");
    assert_eq!(field_text(Field::Rename, &window, &mut cx), None);
    assert_eq!(title(&window, id, &mut cx), "sh");
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn home_and_end_move_to_the_start_and_the_end(cx: &mut TestAppContext) {
    assert_edits("field-home", "a b c home x end y", "xabcy", cx);
}

#[gpui::test]
fn delete_removes_the_character_after_the_caret(cx: &mut TestAppContext) {
    assert_edits("field-delete", "a b c left left delete", "ac", cx);
}

#[gpui::test]
fn shift_with_a_move_selects_and_typing_replaces_the_selection(cx: &mut TestAppContext) {
    assert_edits("field-shift", "a b c shift-left shift-left x", "ax", cx);
}

#[gpui::test]
fn a_dead_key_and_a_letter_type_one_accented_letter(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-dead-key"), cx);
    for field in FIELDS {
        open_field(field, &mut cx);
        let input = field_input(field, &window, &mut cx);
        // What macOS hands a text field for ⌥E and then E: the accent as marked text, then the
        // letter in its place.
        cx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.replace_and_mark_text_in_range(None, "´", None, window, cx);
                input.replace_text_in_range(None, "é", window, cx);
            });
        });
        cx.run_until_parked();
        assert_eq!(
            field_text(field, &window, &mut cx).as_deref(),
            Some("é"),
            "{field:?}"
        );
        cx.simulate_keystrokes("escape");
    }
}

#[gpui::test]
fn the_arrows_enter_and_escape_drive_the_palette_and_the_file_search(cx: &mut TestAppContext) {
    let repo = testing::repo("field-list-keys", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    let id = focused(&window, &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    cx.simulate_keystrokes("down down up");
    let selected = window
        .read_with(&cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().selected_index()
        })
        .unwrap();
    // The first command, under the terminal's row and the heading "Commands".
    assert_eq!(selected, 3);
    cx.simulate_keystrokes("escape");
    assert!(!palette_is_open(&window, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));

    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    let search = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                this.file_search().unwrap().read(cx).search().clone()
            })
            .unwrap()
    };
    wait_for("the file search reads the files", &mut cx, |cx| {
        search(cx).matches().len() == 2
    });
    cx.simulate_keystrokes("down");
    assert_eq!(search(&mut cx).selected_index(), Some(1));
    cx.simulate_keystrokes("enter");
    wait_for("the preview shows the file", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
}

#[gpui::test]
fn ctrl_backspace_deletes_the_word_before_the_caret(cx: &mut TestAppContext) {
    assert_edits(
        "field-ctrl-bs",
        "o n e space t w o ctrl-backspace",
        "one ",
        cx,
    );
}

#[gpui::test]
fn a_config_binding_on_a_field_key_waits_while_a_field_has_the_keyboard(cx: &mut TestAppContext) {
    // A key that moves the caret: to the start on macOS, and one word back on Linux.
    let (key, edited) = if cfg!(target_os = "macos") {
        ("cmd-left", "xab c")
    } else {
        ("ctrl-left", "ab xc")
    };
    let (window, mut cx) = open(&testing::folder("field-binding"), cx);
    let new_windows = Rc::new(Cell::new(0));
    let counter = new_windows.clone();
    cx.update(|_, cx| {
        cx.on_action(move |_: &NewWindow, _| counter.set(counter.get() + 1));
    });
    // A command of the window, and a command of the whole app, which GPUI binds with no
    // context.
    for command in ["new-terminal", "new-window"] {
        change_config(&format!("[keys]\n{command} = \"{key}\"\n"), &mut cx);
        for field in FIELDS {
            open_field(field, &mut cx);
            cx.simulate_keystrokes(&format!("a b space c {key} x"));
            assert_eq!(
                field_text(field, &window, &mut cx).as_deref(),
                Some(edited),
                "{command} in {field:?}"
            );
            cx.simulate_keystrokes("escape");
        }
    }
    assert_eq!(rects(&window, &mut cx).len(), 1);
    assert_eq!(new_windows.get(), 0);
    cx.simulate_keystrokes(key);
    assert_eq!(new_windows.get(), 1);
}

#[gpui::test]
fn the_swap_keys_close_a_field_and_swap(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("field-swap"), cx);
    let left = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);
    let side_by_side = rects(&window, &mut cx);
    let swapped = vec![(left, rect(12, 0, 12, 12)), (right, rect(0, 0, 12, 12))];
    for field in FIELDS {
        open_field(field, &mut cx);
        cx.simulate_keystrokes("a");
        cx.simulate_keystrokes(&crate::test_keys("cmd-alt-shift-left"));
        assert_eq!(field_text(field, &window, &mut cx), None, "{field:?}");
        assert_eq!(rects(&window, &mut cx), swapped, "{field:?}");
        assert!(has_keyboard(&window, right, &mut cx), "{field:?}");

        open_field(field, &mut cx);
        cx.simulate_keystrokes("a");
        cx.simulate_keystrokes(&crate::test_keys("cmd-alt-shift-right"));
        assert_eq!(field_text(field, &window, &mut cx), None, "{field:?}");
        assert_eq!(rects(&window, &mut cx), side_by_side, "{field:?}");
        assert!(has_keyboard(&window, right, &mut cx), "{field:?}");
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    #[gpui::test]
    fn cmd_left_and_cmd_right_move_to_the_start_and_the_end(cx: &mut TestAppContext) {
        assert_edits(
            "field-cmd-arrows",
            "a b c cmd-left x cmd-right y",
            "xabcy",
            cx,
        );
    }

    #[gpui::test]
    fn alt_left_and_alt_right_move_one_word(cx: &mut TestAppContext) {
        let keys = "o n e space t w o alt-left x cmd-left alt-right y";
        assert_edits("field-alt-arrows", keys, "oney xtwo", cx);
    }

    #[gpui::test]
    fn alt_backspace_deletes_the_word_before_the_caret(cx: &mut TestAppContext) {
        assert_edits(
            "field-alt-bs",
            "o n e space t w o alt-backspace",
            "one ",
            cx,
        );
    }

    #[gpui::test]
    fn cmd_backspace_deletes_the_text_before_the_caret(cx: &mut TestAppContext) {
        assert_edits("field-cmd-bs", "a b space c d left cmd-backspace", "d", cx);
    }

    #[gpui::test]
    fn cmd_a_selects_all_and_cmd_x_cuts_and_cmd_v_pastes(cx: &mut TestAppContext) {
        assert_edits("field-cut", "a b c cmd-a cmd-x x cmd-v", "xabc", cx);
    }

    #[gpui::test]
    fn cmd_c_copies_the_selection(cx: &mut TestAppContext) {
        assert_edits(
            "field-copy",
            "a b c shift-left cmd-c cmd-left cmd-v",
            "cabc",
            cx,
        );
    }

    #[gpui::test]
    fn cmd_z_undoes_the_last_edit(cx: &mut TestAppContext) {
        assert_edits("field-undo", "a b c cmd-a cmd-x cmd-z", "abc", cx);
    }

    #[gpui::test]
    fn cmd_v_pastes_the_clipboard(cx: &mut TestAppContext) {
        cx.write_to_clipboard(ClipboardItem::new_string("pasted".into()));
        assert_edits("field-paste", "cmd-v", "pasted", cx);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    #[gpui::test]
    fn ctrl_left_and_ctrl_right_move_one_word(cx: &mut TestAppContext) {
        let keys = "o n e space t w o ctrl-left x home ctrl-right y";
        assert_edits("field-ctrl-arrows", keys, "oney xtwo", cx);
    }

    #[gpui::test]
    fn ctrl_a_selects_all_and_ctrl_x_cuts_and_ctrl_v_pastes(cx: &mut TestAppContext) {
        assert_edits("field-cut", "a b c ctrl-a ctrl-x x ctrl-v", "xabc", cx);
    }
}

#[gpui::test]
fn edit_paste_in_the_menu_bar_pastes_into_the_field_that_has_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-menu-paste"), cx);
    for field in FIELDS {
        cx.write_to_clipboard(ClipboardItem::new_string("pasted".into()));
        open_field(field, &mut cx);
        draw(&mut cx);
        cx.dispatch_action(Paste);
        assert_eq!(
            field_text(field, &window, &mut cx).as_deref(),
            Some("pasted"),
            "{field:?}"
        );
        cx.simulate_keystrokes("escape");
    }
}

#[gpui::test]
fn edit_copy_in_the_menu_bar_copies_the_selection_of_the_field(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-menu-copy"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    type_line("api", &mut cx);
    cx.dispatch_action(RenameTerminal);
    draw(&mut cx);
    cx.dispatch_action(Copy);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("api"));
    assert_eq!(title(&window, id, &mut cx), "api");
}

#[gpui::test]
fn a_right_click_in_the_rename_field_opens_no_menu(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("field-right-click"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    let at = title_bounds(id, &mut cx).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    let menu_open = window
        .read_with(&cx, |this, _| this.menu().is_some())
        .unwrap();
    assert!(!menu_open);
    assert_eq!(
        field_text(Field::Rename, &window, &mut cx).as_deref(),
        Some("")
    );
}

/// Checks that the element of `selector`, which holds a field and nothing else, is one line of
/// a `div`'s text high.
fn assert_one_line_high(selector: &'static str, cx: &mut VisualTestContext) {
    let line = cx.update(|window, cx| look::text_line_height(window, cx));
    let height = f32::from(bounds(selector, cx).size.height);
    let size = cx.update(|_, cx| look::font_size(cx));
    assert_eq!(height, line, "{selector} at font size {size}");
}

#[gpui::test]
fn every_field_is_one_line_of_text_high_at_every_font_size(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("field-heights"), cx);
    for font_size in [12., 16.] {
        change_config(&format!("[font]\nsize = {font_size}"), &mut cx);
        cx.dispatch_action(RenameTerminal);
        assert_one_line_high("rename-field", &mut cx);
        press("escape cmd-shift-p", &mut cx);
        assert_one_line_high("query-field", &mut cx);
        press("escape cmd-f", &mut cx);
        assert_one_line_high("search-row-field", &mut cx);
        press("escape cmd-,", &mut cx);
        type_line("font size", &mut cx);
        assert_one_line_high("setting-field", &mut cx);
        press("escape escape", &mut cx);
    }
}
