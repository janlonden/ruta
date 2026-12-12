//! GPUI Kit, which draws the read-only editor, Rendered Markdown and the diff in the preview,
//! and the text fields. This module is in the shell. Kit binds its own keys when it starts, and
//! `actions::bind_keys` clears every binding when the config file changes, so this module keeps
//! Kit's bindings and hands them back.

use std::sync::Arc;

use gpui::{
    AnyView, App, Global, IntoElement, KeyBinding, Keystroke, SharedString, Styled, Window, canvas,
};
use gpui_kit::component::input::{Copy, DeleteToPreviousWordStart, Search};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Theme, ThemeColor, ThemeMode};

use crate::actions::PREVIEW_CONTEXT;
use crate::command::{Command, Platform};
use crate::look;

/// The key context of Kit's text field and editor.
pub(crate) const FIELD_CONTEXT: &str = "Input";
/// The key context of Kit's text view, which draws Rendered Markdown.
const TEXT_VIEW_CONTEXT: &str = "TextView";

struct KitKeys(Vec<KeyBinding>);

impl Global for KitKeys {}

/// Starts Kit once. Later calls do nothing.
pub fn init(cx: &mut App) {
    if cx.has_global::<KitKeys>() {
        return;
    }
    let before = cx.key_bindings().borrow().bindings().len();
    gpui_kit::component::init(cx);
    let swap_keys = swap_keys();
    // Bindings without a context, such as Kit's context menu key, would apply in the
    // terminals too.
    let keys = cx
        .key_bindings()
        .borrow()
        .bindings()
        .skip(before)
        .filter(|binding| binding.predicate().is_some())
        .filter(|binding| {
            !swap_keys
                .iter()
                .any(|key| binding.match_keystrokes(std::slice::from_ref(key)) == Some(false))
        })
        .cloned()
        .chain(own_keys())
        .collect();
    cx.set_global(KitKeys(keys));
}

/// The swap keys, which Kit's field and editor bind too. Without Kit's binding they reach the
/// window, which closes the field and swaps, as `docs/design.md`, section "Keyboard", has it. On
/// Linux and Windows Kit selects with Shift+Alt and Left or Right, and on Linux it adds a cursor
/// with Shift+Alt and Up or Down. GTK and Windows select a word with Ctrl+Shift and an arrow,
/// which Kit binds too.
fn swap_keys() -> Vec<Keystroke> {
    Command::ALL
        .into_iter()
        .filter(|command| matches!(command, Command::Swap(_)))
        // A default key that doesn't parse binds no swap either, because `actions::bind_keys`
        // drops it, so Kit's binding of it takes nothing from the window. The window test
        // `every_command_with_a_key_runs_the_action_that_its_key_is_bound_to` checks that
        // every default key binds.
        .filter_map(|swap| Keystroke::parse(swap.default_keys(Platform::current())).ok())
        .collect()
}

/// The keys that Ruta's text fields, the preview and Rendered Markdown add to Kit's. They come
/// after Kit's, so they win.
fn own_keys() -> Vec<KeyBinding> {
    let (search, platform_key) = if cfg!(target_os = "macos") {
        // Kit deletes one character with Ctrl+Backspace on macOS, and `docs/design.md`,
        // section "Keyboard", has it delete the word before the caret on every platform.
        (
            "cmd-f",
            KeyBinding::new(
                "ctrl-backspace",
                DeleteToPreviousWordStart,
                Some(FIELD_CONTEXT),
            ),
        )
    } else {
        // Kit's text view copies with Ctrl+C on Linux and Windows, and Rendered Markdown copies
        // with the terminal's copy key (`docs/design.md`, Rendered Markdown).
        (
            "ctrl-f",
            KeyBinding::new("ctrl-shift-c", Copy, Some(TEXT_VIEW_CONTEXT)),
        )
    };
    // Kit's editor binds its search key only while it has the keyboard. Elsewhere in the
    // preview the key reaches the preview, which shows Rendered Markdown as source with the
    // search open (`docs/design.md`, Rendered Markdown).
    vec![
        platform_key,
        KeyBinding::new(search, Search, Some(PREVIEW_CONTEXT)),
    ]
}

/// Kit's key bindings, or none before `init`.
pub(crate) fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    cx.try_global::<KitKeys>()
        .map_or_else(Vec::new, |keys| keys.0.clone())
}

/// Gives Kit's views Ruta's font, colors and light or dark mode. Kit's border color is the
/// preview's background, because no hairline is drawn anywhere (`docs/design.md`, Look), so a
/// line that Kit draws in it, such as the line under the editor's search, doesn't show. The
/// search of a text preview sits on the sheet with no frame around its field (`docs/design.md`,
/// Look): its bar takes Kit's popover color and its field Kit's input color, for the field's
/// frame and, in dark mode, its fill. So both are the preview's background. Of the Kit views
/// that Ruta draws, only the tooltip reads the popover color too, and `tooltip` keeps Kit's
/// own color for it. Kit's muted color is the preview's background too, because a diff has one
/// background apart from its added and removed lines, and Kit fills the row at the start of each
/// hunk with it. The color is global in Kit, and of the Kit views that Ruta draws, only the diff
/// reads it. Besides the row at the start of a hunk, it fills a fold of unchanged lines, which
/// shows only when git's context is longer than Kit's 3 lines, and then has the sheet's background
/// as a hunk's row does. Rendered Markdown would take it for a code block, but Ruta gives it a
/// style of its own. The gutter of a text file has no background of its own, because a text file
/// sits straight on the sheet (`docs/design.md`, Sidebar) and the gray of the marked line starts in
/// the gutter, a little before the text. Kit's gutter covers text that scrolls sideways under it,
/// but the preview wraps its lines, so no text does.
pub(crate) fn follow_look(cx: &mut App) {
    init(cx);
    let mode = if look::is_dark(cx) {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    if Theme::global(cx).mode != mode {
        Theme::change(mode, None, cx);
    }
    let theme = look::theme(cx).clone();
    let family = look::font_family(cx);
    let size = gpui::px(look::font_size(cx));
    // The preview and the field that renames a terminal sit on the focused terminal's
    // background, so a selection in them has the color of a selection in a terminal. The fields
    // of the palette and the file search share Kit's one theme, so they get that color too.
    let sheet = look::hsla(theme.terminal_background);
    let colors = [
        sheet,
        look::hsla(theme.foreground),
        sheet,
        look::hsla(theme.dim),
        look::hsla(theme.cursor),
        look::selected_text(&theme, theme.terminal_background),
        sheet,
        sheet,
        sheet,
    ];
    let kit = Theme::global(cx);
    let current = [
        kit.colors.background,
        kit.colors.foreground,
        kit.colors.border,
        kit.colors.muted_foreground,
        kit.colors.caret,
        kit.colors.selection,
        kit.colors.muted,
        kit.colors.popover,
        kit.colors.input,
    ];
    let gutter = Some(gpui::transparent_black());
    // The preview and the fields call this on every render, so a matching theme must not be
    // written again.
    if kit.font_family == family
        && kit.font_size == size
        && current == colors
        && kit.highlight_theme.style.editor_gutter_background == gutter
    {
        return;
    }
    let [
        background,
        foreground,
        border,
        muted_foreground,
        caret,
        selection,
        muted,
        popover,
        input,
    ] = colors;
    Theme::update(cx, |kit| {
        kit.font_family = family.clone();
        kit.mono_font_family = family;
        kit.font_size = size;
        kit.mono_font_size = size;
        kit.colors.background = background;
        kit.colors.foreground = foreground;
        kit.colors.border = border;
        // The placeholder of a field.
        kit.colors.muted_foreground = muted_foreground;
        kit.colors.caret = caret;
        kit.colors.selection = selection;
        kit.colors.muted = muted;
        kit.colors.popover = popover;
        kit.colors.input = input;
        let mut highlight = (*kit.highlight_theme).clone();
        highlight.style.editor_gutter_background = gutter;
        kit.highlight_theme = Arc::new(highlight);
    });
}

/// Kit's tooltip with `text`, in Kit's own popover color for the light or dark mode, which
/// `follow_look` gives to the search of a text preview in its place.
pub(crate) fn tooltip(text: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    let popover = if look::is_dark(cx) {
        ThemeColor::dark().popover
    } else {
        ThemeColor::light().popover
    };
    Tooltip::new(text).bg(popover).build(window, cx)
}

/// An element that draws nothing and runs `scroll` once per frame, after the window lays out
/// and before the elements after it prepaint. Kit resets the scroll of its editor and its text
/// view while they lay out, so a scroll set earlier is lost, and the preview scrolls them here
/// instead, before their own prepaint places the text.
pub(crate) fn scroll_after_layout(
    scroll: impl FnOnce(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(move |_, window, cx| scroll(window, cx), |_, (), _, _| {}).absolute()
}
