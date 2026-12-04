//! Tests of the bytes that key presses send to a terminal program.

use super::*;

/// Builds a key press the way macOS delivers it. `key` is the key on the keyboard, and
/// `key_char` is the character the layout types.
fn press(modifiers: &str, key: &str, key_char: Option<&str>) -> Option<Vec<u8>> {
    press_in(TermMode::empty(), modifiers, key, key_char)
}

fn press_in(mode: TermMode, modifiers: &str, key: &str, key_char: Option<&str>) -> Option<Vec<u8>> {
    let option = OptionKey::Character;
    encode_with(Platform::MacOs, option, mode, modifiers, key, key_char)
}

/// Builds a key press on `platform`. The `cmd` modifier is Cmd on macOS and Super on Linux.
fn press_on(platform: Platform, mode: TermMode, modifiers: &str, key: &str) -> Option<Vec<u8>> {
    encode_with(platform, OptionKey::Character, mode, modifiers, key, None)
}

/// Builds a key press on `platform` with the Option key set to `option`.
fn press_with(
    platform: Platform,
    option: OptionKey,
    modifiers: &str,
    key: &str,
) -> Option<Vec<u8>> {
    encode_with(platform, option, TermMode::empty(), modifiers, key, None)
}

/// Builds a key press on `platform` whose keys type `key_char`.
fn typing_on(
    platform: Platform,
    modifiers: &str,
    key: &str,
    key_char: Option<&str>,
) -> Option<Vec<u8>> {
    let (option, mode) = (OptionKey::Character, TermMode::empty());
    encode_with(platform, option, mode, modifiers, key, key_char)
}

fn encode_with(
    platform: Platform,
    option: OptionKey,
    mode: TermMode,
    modifiers: &str,
    key: &str,
    character: Option<&str>,
) -> Option<Vec<u8>> {
    let modifiers = Modifiers {
        control: modifiers.contains("ctrl"),
        alt: modifiers.contains("alt"),
        shift: modifiers.contains("shift"),
        platform: modifiers.contains("cmd"),
    };
    let press = KeyPress {
        key,
        modifiers,
        character,
    };
    encode(&press, mode, platform, option)
}

#[test]
fn option_as_meta_sends_escape_and_the_key_without_option() {
    let meta = |modifiers, key| press_with(Platform::MacOs, OptionKey::Meta, modifiers, key);
    assert_eq!(meta("alt", "b"), Some(b"\x1bb".to_vec()));
    assert_eq!(meta("alt shift", "b"), Some(b"\x1bB".to_vec()));
    assert_eq!(meta("alt", "."), Some(b"\x1b.".to_vec()));
    // macOS reports Option+Shift+. as the key `>` without Shift.
    assert_eq!(meta("alt", ">"), Some(b"\x1b>".to_vec()));
    // The keys that already sent the editing bytes keep them.
    assert_eq!(meta("alt", "left"), Some(b"\x1bb".to_vec()));
    assert_eq!(meta("alt", "backspace"), Some(b"\x1b\x7f".to_vec()));
}

#[test]
fn option_with_a_letter_types_the_macos_character_without_the_setting() {
    assert_eq!(press("alt", "a", Some("å")), None);
}

#[test]
fn alt_with_a_letter_sends_escape_and_the_letter_on_linux_whatever_the_setting() {
    for option in [OptionKey::Character, OptionKey::Meta] {
        let linux = |modifiers, key| press_with(Platform::Linux, option, modifiers, key);
        assert_eq!(linux("alt", "b"), Some(b"\x1bb".to_vec()));
        assert_eq!(linux("alt shift", "b"), Some(b"\x1bB".to_vec()));
    }
}

#[test]
fn alt_with_a_letter_sends_escape_and_the_letter_on_windows_whatever_the_setting() {
    for option in [OptionKey::Character, OptionKey::Meta] {
        let windows = |modifiers, key| press_with(Platform::Windows, option, modifiers, key);
        assert_eq!(windows("alt", "b"), Some(b"\x1bb".to_vec()));
    }
}

#[test]
fn altgr_with_a_letter_is_left_to_the_input_handler_on_windows() {
    // Windows reports AltGr as Ctrl+Alt. Swedish: AltGr+E types €. German: AltGr+Q types @.
    let windows = |key, key_char| typing_on(Platform::Windows, "ctrl alt", key, Some(key_char));
    assert_eq!(windows("e", "€"), None);
    assert_eq!(windows("q", "@"), None);
}

#[test]
fn altgr_with_a_digit_is_left_to_the_input_handler_on_windows() {
    // Swedish: AltGr+2 types @.
    assert_eq!(
        typing_on(Platform::Windows, "ctrl alt", "2", Some("@")),
        None
    );
}

#[test]
fn ctrl_alt_with_an_arrow_sends_the_xterm_sequence_on_windows() {
    let windows = typing_on(Platform::Windows, "ctrl alt", "left", None);
    assert_eq!(windows, Some(b"\x1b[1;7D".to_vec()));
}

#[test]
fn ctrl_alt_with_a_letter_that_has_no_altgr_character_sends_its_control_code_on_windows() {
    // Swedish: AltGr+A types nothing, so GPUI gives no character.
    let windows = typing_on(Platform::Windows, "ctrl alt", "a", None);
    assert_eq!(windows, Some(vec![0x01]));
}

#[test]
fn ctrl_alt_with_a_character_sends_its_control_code_on_macos_and_linux() {
    for platform in [Platform::MacOs, Platform::Linux] {
        let chord = typing_on(platform, "ctrl alt", "e", Some("€"));
        assert_eq!(chord, Some(vec![0x05]));
    }
}

#[test]
fn a_letter_is_left_to_the_input_handler() {
    // The input handler writes typed text, so dead keys and input methods can compose it.
    assert_eq!(press("", "a", Some("a")), None);
    assert_eq!(press("shift", "a", Some("A")), None);
    assert_eq!(press("", "space", Some(" ")), None);
}

#[test]
fn option_with_a_character_key_is_left_to_the_input_handler() {
    // Swedish layout: Option+2 types @ and Option+8 types [.
    assert_eq!(press("alt", "2", Some("@")), None);
    assert_eq!(press("alt", "8", Some("[")), None);
}

#[test]
fn enter_sends_carriage_return() {
    assert_eq!(press("", "enter", Some("\n")), Some(b"\r".to_vec()));
    assert_eq!(press("shift", "enter", Some("\n")), Some(b"\r".to_vec()));
}

#[test]
fn ctrl_chords_send_control_codes() {
    assert_eq!(press("ctrl", "c", None), Some(vec![0x03]));
    assert_eq!(press("ctrl", "a", None), Some(vec![0x01]));
    assert_eq!(press("ctrl", "space", Some(" ")), Some(vec![0x00]));
    assert_eq!(press("ctrl", "[", None), Some(vec![0x1b]));
}

#[test]
fn ctrl_with_a_key_that_has_no_control_code_sends_nothing() {
    assert_eq!(press("ctrl", "1", None), None);
}

#[test]
fn arrows_send_cursor_sequences() {
    assert_eq!(press("", "up", None), Some(b"\x1b[A".to_vec()));
    assert_eq!(press("", "left", None), Some(b"\x1b[D".to_vec()));
}

#[test]
fn arrows_follow_application_cursor_mode() {
    let up = press_in(TermMode::APP_CURSOR, "", "up", None);
    assert_eq!(up, Some(b"\x1bOA".to_vec()));
}

#[test]
fn home_and_end_follow_application_cursor_mode() {
    let home = press_in(TermMode::APP_CURSOR, "", "home", None);
    let end = press_in(TermMode::APP_CURSOR, "", "end", None);
    assert_eq!(home, Some(b"\x1bOH".to_vec()));
    assert_eq!(end, Some(b"\x1bOF".to_vec()));
}

#[test]
fn option_left_and_right_move_by_word_on_macos() {
    assert_eq!(press("alt", "left", None), Some(b"\x1bb".to_vec()));
    assert_eq!(press("alt", "right", None), Some(b"\x1bf".to_vec()));
}

#[test]
fn alt_left_and_right_send_the_xterm_sequences_on_linux_whatever_the_setting() {
    for option in [OptionKey::Character, OptionKey::Meta] {
        let linux = |key| press_with(Platform::Linux, option, "alt", key);
        assert_eq!(linux("left"), Some(b"\x1b[1;3D".to_vec()));
        assert_eq!(linux("right"), Some(b"\x1b[1;3C".to_vec()));
    }
}

#[test]
fn modified_arrows_carry_the_xterm_modifier() {
    assert_eq!(press("shift", "up", None), Some(b"\x1b[1;2A".to_vec()));
    assert_eq!(press("alt", "up", None), Some(b"\x1b[1;3A".to_vec()));
    assert_eq!(press("ctrl", "right", None), Some(b"\x1b[1;5C".to_vec()));
}

#[test]
fn editing_keys_send_their_sequences() {
    assert_eq!(press("", "backspace", None), Some(vec![0x7f]));
    assert_eq!(press("alt", "backspace", None), Some(b"\x1b\x7f".to_vec()));
    assert_eq!(press("", "escape", None), Some(vec![0x1b]));
    assert_eq!(press("", "tab", Some("\t")), Some(b"\t".to_vec()));
    assert_eq!(press("shift", "tab", None), Some(b"\x1b[Z".to_vec()));
    assert_eq!(press("", "delete", None), Some(b"\x1b[3~".to_vec()));
    assert_eq!(press("", "home", None), Some(b"\x1b[H".to_vec()));
    assert_eq!(press("", "pageup", None), Some(b"\x1b[5~".to_vec()));
    assert_eq!(press("", "f1", None), Some(b"\x1bOP".to_vec()));
    assert_eq!(press("", "f5", None), Some(b"\x1b[15~".to_vec()));
}

#[test]
fn ctrl_backspace_deletes_the_word_before_the_cursor() {
    assert_eq!(press("ctrl", "backspace", None), Some(vec![0x17]));
}

#[test]
fn cmd_left_and_right_move_to_the_start_and_end_of_the_line() {
    assert_eq!(press("cmd", "left", None), Some(vec![0x01]));
    assert_eq!(press("cmd", "right", None), Some(vec![0x05]));
}

#[test]
fn cmd_backspace_clears_the_line() {
    assert_eq!(press("cmd", "backspace", None), Some(vec![0x15]));
}

#[test]
fn super_with_an_arrow_or_backspace_sends_nothing_on_linux() {
    let linux = |key| press_on(Platform::Linux, TermMode::empty(), "cmd", key);
    assert_eq!(linux("left"), None);
    assert_eq!(linux("right"), None);
    assert_eq!(linux("backspace"), None);
}

#[test]
fn cmd_chords_send_nothing() {
    // Cmd chords are Ruta's commands, never input for the shell.
    assert_eq!(press("cmd", "k", None), None);
    // Only Cmd alone with the arrow or Backspace edits the line.
    assert_eq!(press("cmd-shift", "left", None), None);
    assert_eq!(press("cmd-alt", "right", None), None);
    assert_eq!(press("cmd-ctrl", "backspace", None), None);
}

#[test]
fn the_wheel_on_the_alternate_screen_sends_arrows() {
    assert_eq!(wheel_arrows(3, TermMode::empty()), b"\x1b[A\x1b[A\x1b[A");
    assert_eq!(wheel_arrows(-2, TermMode::APP_CURSOR), b"\x1bOB\x1bOB");
}

#[test]
fn pasted_line_breaks_become_returns() {
    assert_eq!(paste("a\r\nb\nc", TermMode::empty()), b"a\rb\rc");
}

#[test]
fn a_bracketed_paste_is_wrapped_and_loses_its_escapes() {
    assert_eq!(
        paste("a\x1b[201~b", TermMode::BRACKETED_PASTE),
        b"\x1b[200~a[201~b\x1b[201~"
    );
}

#[test]
fn a_program_that_asked_for_focus_reports_gets_them() {
    assert_eq!(
        focus_report(true, TermMode::FOCUS_IN_OUT),
        Some(&b"\x1b[I"[..])
    );
    assert_eq!(
        focus_report(false, TermMode::FOCUS_IN_OUT),
        Some(&b"\x1b[O"[..])
    );
    assert_eq!(focus_report(true, TermMode::empty()), None);
}

/// The flags that Claude Code turns on: disambiguate the escape codes and report alternate
/// keys.
const KITTY: TermMode = TermMode::DISAMBIGUATE_ESC_CODES.union(TermMode::REPORT_ALTERNATE_KEYS);

#[test]
fn shift_enter_is_told_from_enter_under_the_kitty_protocol() {
    assert_eq!(
        press_in(KITTY, "", "enter", Some("\n")),
        Some(b"\r".to_vec())
    );
    let shift_enter = press_in(KITTY, "shift", "enter", Some("\n"));
    assert_eq!(shift_enter, Some(b"\x1b[13;2u".to_vec()));
    assert_eq!(
        press_in(KITTY, "ctrl", "enter", None),
        Some(b"\x1b[13;5u".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "alt", "enter", None),
        Some(b"\x1b[13;3u".to_vec())
    );
}

#[test]
fn escape_sends_its_code_under_the_kitty_protocol() {
    assert_eq!(
        press_in(KITTY, "", "escape", None),
        Some(b"\x1b[27u".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "shift", "escape", None),
        Some(b"\x1b[27;2u".to_vec())
    );
}

#[test]
fn modified_tab_and_backspace_send_their_codes_under_the_kitty_protocol() {
    assert_eq!(press_in(KITTY, "", "tab", Some("\t")), Some(b"\t".to_vec()));
    assert_eq!(
        press_in(KITTY, "shift", "tab", None),
        Some(b"\x1b[9;2u".to_vec())
    );
    assert_eq!(press_in(KITTY, "", "backspace", None), Some(vec![0x7f]));
    let shift_backspace = press_in(KITTY, "shift", "backspace", None);
    assert_eq!(shift_backspace, Some(b"\x1b[127;2u".to_vec()));
}

#[test]
fn the_line_editing_backspaces_keep_their_bytes_under_the_kitty_protocol() {
    assert_eq!(
        press_in(KITTY, "alt", "backspace", None),
        Some(b"\x1b\x7f".to_vec())
    );
    assert_eq!(press_in(KITTY, "ctrl", "backspace", None), Some(vec![0x17]));
}

#[test]
fn ctrl_chords_send_the_key_code_and_modifier_under_the_kitty_protocol() {
    assert_eq!(
        press_in(KITTY, "ctrl", "c", None),
        Some(b"\x1b[99;5u".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "ctrl", "1", None),
        Some(b"\x1b[49;5u".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "ctrl", "space", Some(" ")),
        Some(b"\x1b[32;5u".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "ctrl alt", "e", Some("€")),
        Some(b"\x1b[101;7u".to_vec())
    );
}

#[test]
fn a_shifted_letter_reports_its_upper_case_when_the_program_asks_for_alternate_keys() {
    let alternate = press_in(KITTY, "ctrl shift", "a", None);
    assert_eq!(alternate, Some(b"\x1b[97:65;6u".to_vec()));
    let plain = press_in(TermMode::DISAMBIGUATE_ESC_CODES, "ctrl shift", "a", None);
    assert_eq!(plain, Some(b"\x1b[97;6u".to_vec()));
}

#[test]
fn alt_with_a_letter_follows_the_option_setting_under_the_kitty_protocol() {
    let meta = encode_with(Platform::MacOs, OptionKey::Meta, KITTY, "alt", "b", None);
    assert_eq!(meta, Some(b"\x1b[98;3u".to_vec()));
    assert_eq!(press_in(KITTY, "alt", "a", Some("å")), None);
    let linux = encode_with(
        Platform::Linux,
        OptionKey::Character,
        KITTY,
        "alt",
        "b",
        None,
    );
    assert_eq!(linux, Some(b"\x1b[98;3u".to_vec()));
}

#[test]
fn altgr_still_types_its_character_on_windows_under_the_kitty_protocol() {
    let altgr = encode_with(
        Platform::Windows,
        OptionKey::Character,
        KITTY,
        "ctrl alt",
        "e",
        Some("€"),
    );
    assert_eq!(altgr, None);
}

#[test]
fn text_arrows_and_line_editing_keys_keep_their_bytes_under_the_kitty_protocol() {
    assert_eq!(press_in(KITTY, "", "a", Some("a")), None);
    assert_eq!(press_in(KITTY, "shift", "a", Some("A")), None);
    assert_eq!(press_in(KITTY, "", "up", None), Some(b"\x1b[A".to_vec()));
    assert_eq!(
        press_in(KITTY, "ctrl", "right", None),
        Some(b"\x1b[1;5C".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "alt", "left", None),
        Some(b"\x1bb".to_vec())
    );
    assert_eq!(press_in(KITTY, "cmd", "backspace", None), Some(vec![0x15]));
    assert_eq!(press_in(KITTY, "", "f3", None), Some(b"\x1bOR".to_vec()));
}

#[test]
fn modified_function_and_editing_keys_carry_the_modifier_under_the_kitty_protocol() {
    assert_eq!(
        press_in(KITTY, "ctrl", "delete", None),
        Some(b"\x1b[3;5~".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "shift", "f1", None),
        Some(b"\x1b[1;2P".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "shift", "f3", None),
        Some(b"\x1b[13;2~".to_vec())
    );
    assert_eq!(
        press_in(KITTY, "alt", "f5", None),
        Some(b"\x1b[15;3~".to_vec())
    );
}

#[test]
fn enter_tab_and_backspace_send_their_codes_when_the_program_asks_for_every_key() {
    let every = TermMode::REPORT_ALL_KEYS_AS_ESC;
    assert_eq!(
        press_in(every, "", "enter", Some("\n")),
        Some(b"\x1b[13u".to_vec())
    );
    assert_eq!(
        press_in(every, "", "tab", Some("\t")),
        Some(b"\x1b[9u".to_vec())
    );
    assert_eq!(
        press_in(every, "", "backspace", None),
        Some(b"\x1b[127u".to_vec())
    );
    assert_eq!(press_in(every, "", "a", Some("a")), None);
}

#[test]
fn option_delete_deletes_the_next_word_on_macos() {
    assert_eq!(press("alt", "delete", None), Some(b"\x1bd".to_vec()));
    assert_eq!(
        press_in(KITTY, "alt", "delete", None),
        Some(b"\x1bd".to_vec())
    );
    let meta = press_with(Platform::MacOs, OptionKey::Meta, "alt", "delete");
    assert_eq!(meta, Some(b"\x1bd".to_vec()));
}

#[test]
fn ctrl_delete_deletes_the_next_word_on_linux_and_windows() {
    for platform in [Platform::Linux, Platform::Windows] {
        for mode in [TermMode::empty(), KITTY] {
            let bytes = press_on(platform, mode, "ctrl", "delete");
            assert_eq!(bytes, Some(b"\x1bd".to_vec()));
        }
    }
}

#[test]
fn cmd_delete_deletes_to_the_end_of_the_line_on_macos() {
    assert_eq!(press("cmd", "delete", None), Some(vec![0x0b]));
    assert_eq!(press_in(KITTY, "cmd", "delete", None), Some(vec![0x0b]));
    for platform in [Platform::Linux, Platform::Windows] {
        assert_eq!(press_on(platform, TermMode::empty(), "cmd", "delete"), None);
    }
}

#[test]
fn modified_insert_delete_and_page_keys_carry_the_xterm_modifier() {
    for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
        let send = |modifiers, key| press_on(platform, TermMode::empty(), modifiers, key);
        assert_eq!(send("shift", "delete"), Some(b"\x1b[3;2~".to_vec()));
        assert_eq!(send("ctrl shift", "delete"), Some(b"\x1b[3;6~".to_vec()));
        assert_eq!(send("ctrl", "insert"), Some(b"\x1b[2;5~".to_vec()));
        assert_eq!(send("alt", "insert"), Some(b"\x1b[2;3~".to_vec()));
        assert_eq!(send("ctrl", "pageup"), Some(b"\x1b[5;5~".to_vec()));
        assert_eq!(send("alt", "pagedown"), Some(b"\x1b[6;3~".to_vec()));
        assert_eq!(send("shift", "pagedown"), Some(b"\x1b[6;2~".to_vec()));
    }
    assert_eq!(press("ctrl", "delete", None), Some(b"\x1b[3;5~".to_vec()));
    let linux = press_on(Platform::Linux, TermMode::empty(), "alt", "delete");
    assert_eq!(linux, Some(b"\x1b[3;3~".to_vec()));
    let windows = press_on(Platform::Windows, TermMode::empty(), "alt", "delete");
    assert_eq!(windows, Some(b"\x1b[3;3~".to_vec()));
}

#[test]
fn alt_delete_keeps_the_xterm_modifier_under_the_kitty_protocol_on_linux_and_windows() {
    for platform in [Platform::Linux, Platform::Windows] {
        let bytes = press_on(platform, KITTY, "alt", "delete");
        assert_eq!(bytes, Some(b"\x1b[3;3~".to_vec()));
    }
}
