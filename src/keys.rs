//! Turns key presses into the bytes a terminal program expects. This module is in the pure
//! core, so the view converts GPUI's keystroke first.

use alacritty_terminal::term::TermMode;

use crate::command::Platform;

/// The modifier keys held down during a key press.
// Each modifier key is down or up on its own, so one bool per key is the plain model.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Modifiers {
    /// Ctrl.
    pub(crate) control: bool,
    /// Alt, which macOS calls Option.
    pub(crate) alt: bool,
    /// Shift.
    pub(crate) shift: bool,
    /// Cmd on macOS, Super on Linux and Win on Windows.
    pub(crate) platform: bool,
}

impl Modifiers {
    const ALT: Self = Self {
        control: false,
        alt: true,
        shift: false,
        platform: false,
    };
    const CONTROL: Self = Self {
        alt: false,
        control: true,
        ..Self::ALT
    };
    const PLATFORM: Self = Self {
        alt: false,
        platform: true,
        ..Self::ALT
    };
}

/// What Option and a key that types a character send on macOS, from the setting
/// `option-as-meta` (`docs/design.md`, Keyboard).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionKey {
    /// The character that the layout types with Option, such as `å`.
    Character,
    /// ESC and the character that the key types without Option, as Alt sends on Linux.
    Meta,
}

/// One key press. `key` names the key on the keyboard, such as `a`, `enter` or `left`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyPress<'a> {
    /// The name of the key.
    pub(crate) key: &'a str,
    /// The modifier keys held down.
    pub(crate) modifiers: Modifiers,
    /// The text that the layout types for the key with the modifier keys held, such as `€`
    /// for `AltGr` and E on a Swedish layout. `None` for a key that types nothing.
    pub(crate) character: Option<&'a str>,
}

/// Returns the bytes for a key that is not text: named keys, Ctrl chords, modified arrows and,
/// on macOS, the Cmd chords that edit the line. Where Alt is Meta (always on Linux and
/// Windows, and on macOS with `OptionKey::Meta`), Alt and a key that types a character also
/// returns ESC and that character. Returns `None` for other Cmd chords, which are Ruta's
/// commands, and for keys that type text, which the view's input handler writes so that dead
/// keys and input methods can compose. On Windows that includes Ctrl+Alt with a key that
/// types a character, because Windows reports `AltGr` as Ctrl+Alt. While the program has
/// turned on the Kitty keyboard protocol, the keys that the protocol tells apart send its
/// sequences instead (`kitty`).
pub(crate) fn encode(
    press: &KeyPress,
    mode: TermMode,
    platform: Platform,
    option: OptionKey,
) -> Option<Vec<u8>> {
    let modifiers = press.modifiers;
    if modifiers.platform {
        return cmd_chord(press, platform);
    }
    if platform == Platform::Windows && altgr_character(press) {
        return None;
    }
    // GPUI on Linux gives the input handler no text while Alt is down, so Alt is always Meta
    // there, as in GNOME Terminal and Konsole. Windows Terminal makes Alt Meta too.
    let alt_is_meta = match platform {
        Platform::MacOs => option == OptionKey::Meta,
        Platform::Linux | Platform::Windows => true,
    };
    if let Some(bytes) = word_key(press, platform) {
        return Some(bytes.to_vec());
    }
    if let Some(bytes) = kitty(press, mode, alt_is_meta) {
        return Some(bytes);
    }
    if alt_is_meta && let Some(bytes) = meta(press) {
        return Some(bytes);
    }
    if let Some(letter) = cursor_key_letter(press.key) {
        return Some(cursor_key(letter, modifiers, mode));
    }
    if let Some(number) = tilde_key_number(press.key) {
        return Some(tilde_key(number, modifiers));
    }
    let named: Option<&[u8]> = match press.key {
        "enter" => Some(b"\r"),
        "backspace" if modifiers.alt => Some(b"\x1b\x7f"),
        // ^W deletes a word in zsh, bash and vim's insert mode, and VS Code's terminal sends
        // it too. xterm's ^H deletes one character in zsh.
        "backspace" if modifiers.control => Some(b"\x17"),
        "backspace" => Some(b"\x7f"),
        "escape" => Some(b"\x1b"),
        "tab" if modifiers.shift => Some(b"\x1b[Z"),
        "tab" => Some(b"\t"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };
    if let Some(bytes) = named {
        return Some(bytes.to_vec());
    }
    if modifiers.control {
        return control_code(press.key).map(|code| vec![code]);
    }
    None
}

/// The Kitty keyboard protocol's sequence for a key that legacy bytes can't tell apart, for a
/// program that turned the protocol on. Returns `None` for the keys whose legacy bytes the
/// protocol keeps: unmodified keys, arrows, Home, End, Insert, Delete, Page Up and Page Down,
/// which already carry xterm's modifier, and Alt or Ctrl alone with Backspace, which edit the
/// line (`docs/design.md`, Keyboard). Keys that type text with no modifier or with Shift alone
/// stay with the input handler, even when the program asks for every key as a sequence, so
/// that dead keys and input methods can compose.
fn kitty(press: &KeyPress, mode: TermMode, alt_is_meta: bool) -> Option<Vec<u8>> {
    let every_key = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);
    if !every_key && !mode.contains(TermMode::DISAMBIGUATE_ESC_CODES) {
        return None;
    }
    let modifiers = press.modifiers;
    let parameter = xterm_modifier(modifiers);
    let modified = parameter.is_some();
    let parameter = parameter.unwrap_or(1);
    let csi_u = |code: String| match parameter {
        1 => format!("\x1b[{code}u").into_bytes(),
        _ => format!("\x1b[{code};{parameter}u").into_bytes(),
    };
    let tilde = |number: u8| tilde_key(number, modifiers);
    let line_editing = modifiers == Modifiers::ALT || modifiers == Modifiers::CONTROL;
    match press.key {
        "escape" => Some(csi_u("27".into())),
        "enter" if modified || every_key => Some(csi_u("13".into())),
        "tab" if modified || every_key => Some(csi_u("9".into())),
        "backspace" if (modified && !line_editing) || (every_key && !modified) => {
            Some(csi_u("127".into()))
        }
        _ if !modified => None,
        "f1" => Some(format!("\x1b[1;{parameter}P").into_bytes()),
        "f2" => Some(format!("\x1b[1;{parameter}Q").into_bytes()),
        // The protocol moves F3 off `CSI R`, which is also the cursor position report.
        "f3" => Some(tilde(13)),
        "f4" => Some(format!("\x1b[1;{parameter}S").into_bytes()),
        "f5" => Some(tilde(15)),
        "f6" => Some(tilde(17)),
        "f7" => Some(tilde(18)),
        "f8" => Some(tilde(19)),
        "f9" => Some(tilde(20)),
        "f10" => Some(tilde(21)),
        "f11" => Some(tilde(23)),
        "f12" => Some(tilde(24)),
        _ if !(modifiers.control || (modifiers.alt && alt_is_meta)) => None,
        "space" => Some(csi_u("32".into())),
        key => {
            let mut chars = key.chars();
            let (Some(character), None) = (chars.next(), chars.next()) else {
                return None;
            };
            let code = u32::from(character);
            let mut shifted = character.to_uppercase();
            let alternate = match (shifted.next(), shifted.next()) {
                (Some(upper), None)
                    if modifiers.shift
                        && upper != character
                        && mode.contains(TermMode::REPORT_ALTERNATE_KEYS) =>
                {
                    Some(u32::from(upper))
                }
                _ => None,
            };
            Some(csi_u(match alternate {
                Some(upper) => format!("{code}:{upper}"),
                None => code.to_string(),
            }))
        }
    }
}

/// The line-editing bytes of the Cmd chords on macOS. `⌘←`, `⌘→` and `⌘⌫` send `^A`, `^E` and
/// `^U`, as Ghostty does. `⌘fn⌫` sends `^K`, which deletes to the end of the line. Linux
/// terminals send nothing for Super with these keys, so Ruta doesn't either.
fn cmd_chord(press: &KeyPress, platform: Platform) -> Option<Vec<u8>> {
    if platform != Platform::MacOs || press.modifiers != Modifiers::PLATFORM {
        return None;
    }
    match press.key {
        "left" => Some(vec![0x01]),
        "right" => Some(vec![0x05]),
        "backspace" => Some(vec![0x15]),
        "delete" => Some(vec![0x0b]),
        _ => None,
    }
}

/// ESC and the character of a key that types one, for Option or Alt held without Ctrl. GPUI
/// names the key by the character it types without Option, and with Shift only for a letter,
/// so a shifted letter is the upper case of the key.
fn meta(press: &KeyPress) -> Option<Vec<u8>> {
    let modifiers = press.modifiers;
    if !modifiers.alt || modifiers.control {
        return None;
    }
    let mut keys = press.key.chars();
    let (Some(key), None) = (keys.next(), keys.next()) else {
        return None;
    };
    let mut bytes = vec![0x1b];
    let mut push = |character: char| {
        bytes.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
    };
    if modifiers.shift {
        key.to_uppercase().for_each(&mut push);
    } else {
        push(key);
    }
    Some(bytes)
}

/// Whether Ctrl and Alt are down and the key types a character, as `AltGr` and E type `€` on a
/// Swedish layout. A Ctrl+Alt chord that types nothing, such as Ctrl+Alt and an arrow, has no
/// character.
fn altgr_character(press: &KeyPress) -> bool {
    press.modifiers.control
        && press.modifiers.alt
        && press
            .character
            .is_some_and(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

/// The bytes that paste `text` into the shell. Line breaks become returns, as a typed Enter
/// sends. In bracketed paste mode the text is wrapped in the marks that tell the program it
/// was pasted, and loses its escapes, so a pasted end mark can't end the paste early.
pub(crate) fn paste(text: &str, mode: TermMode) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.into_bytes()
    }
}

/// The report of the terminal gaining or losing the keyboard, for a program that asked for
/// them.
pub(crate) fn focus_report(focused: bool, mode: TermMode) -> Option<&'static [u8]> {
    if !mode.contains(TermMode::FOCUS_IN_OUT) {
        return None;
    }
    Some(if focused { b"\x1b[I" } else { b"\x1b[O" })
}

/// The arrow keys that scroll a program on the alternate screen, such as `less`, by a number
/// of lines. A positive number scrolls up.
pub(crate) fn wheel_arrows(lines: i32, mode: TermMode) -> Vec<u8> {
    let letter = if lines > 0 { b'A' } else { b'B' };
    cursor_key(letter, Modifiers::default(), mode).repeat(lines.unsigned_abs() as usize)
}

/// The readline bytes that move one word or delete the next word: `⌥←`, `⌥→` and `fn⌥⌫` on
/// macOS, and `Ctrl+Delete` on Linux and Windows. They edit the line, so they keep these bytes
/// under the Kitty protocol (`docs/design.md`, Keyboard).
fn word_key(press: &KeyPress, platform: Platform) -> Option<&'static [u8]> {
    // macOS terminals send these, and zsh binds them by default but not the xterm form.
    // GNOME Terminal and Konsole send the xterm form for Alt and an arrow, so Linux falls
    // through to it.
    let macos_alt = platform == Platform::MacOs && press.modifiers == Modifiers::ALT;
    // zsh and bash bind nothing to xterm's `ESC [3;5~`. ConPTY turns `ESC d` into Alt+D,
    // which PSReadLine binds to KillWord.
    let non_macos_control = platform != Platform::MacOs && press.modifiers == Modifiers::CONTROL;
    match press.key {
        "left" if macos_alt => Some(b"\x1bb"),
        "right" if macos_alt => Some(b"\x1bf"),
        "delete" if macos_alt || non_macos_control => Some(b"\x1bd"),
        _ => None,
    }
}

fn cursor_key(letter: u8, modifiers: Modifiers, mode: TermMode) -> Vec<u8> {
    match xterm_modifier(modifiers) {
        // The parameter is from 2 to 8, so it is one digit.
        Some(parameter) => vec![0x1b, b'[', b'1', b';', b'0' + parameter, letter],
        None if mode.contains(TermMode::APP_CURSOR) => vec![0x1b, b'O', letter],
        None => vec![0x1b, b'[', letter],
    }
}

/// The modifier parameter xterm puts in sequences such as `ESC [1;5C`.
fn xterm_modifier(modifiers: Modifiers) -> Option<u8> {
    let bits =
        u8::from(modifiers.shift) | u8::from(modifiers.alt) << 1 | u8::from(modifiers.control) << 2;
    (bits != 0).then_some(bits + 1)
}

/// xterm's sequence for a key that ends in `~`, such as `ESC [3~` for Delete, with the
/// modifier parameter when a modifier is held, as in `ESC [3;5~` for Ctrl+Delete.
fn tilde_key(number: u8, modifiers: Modifiers) -> Vec<u8> {
    // The number is from 2 to 24, so it has one or two digits. The parameter is from 2 to 8.
    let mut bytes = vec![0x1b, b'['];
    if number >= 10 {
        bytes.push(b'0' + number / 10);
    }
    bytes.push(b'0' + number % 10);
    if let Some(parameter) = xterm_modifier(modifiers) {
        bytes.extend([b';', b'0' + parameter]);
    }
    bytes.push(b'~');
    bytes
}

/// The number in xterm's sequence for Insert, Delete, Page Up and Page Down, such as 3 in
/// `ESC [3~`.
fn tilde_key_number(key: &str) -> Option<u8> {
    match key {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
        _ => None,
    }
}

fn cursor_key_letter(key: &str) -> Option<u8> {
    match key {
        "up" => Some(b'A'),
        "down" => Some(b'B'),
        "right" => Some(b'C'),
        "left" => Some(b'D'),
        "home" => Some(b'H'),
        "end" => Some(b'F'),
        _ => None,
    }
}

fn control_code(key: &str) -> Option<u8> {
    if key == "space" {
        return Some(0);
    }
    match key.as_bytes() {
        [byte @ (b'a'..=b'z' | b'@'..=b'_')] => Some(byte & 0x1f),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
