use super::*;

#[test]
fn blank_text_without_an_underline_or_a_strikethrough_draws_nothing() {
    assert!(draws_nothing("   ", Flags::empty()));
    assert!(draws_nothing("   ", Flags::BOLD | Flags::ITALIC));
}

#[test]
fn blank_text_with_an_underline_or_a_strikethrough_draws_its_line() {
    assert!(!draws_nothing("   ", style_flags(Flags::DOUBLE_UNDERLINE)));
    assert!(!draws_nothing("   ", style_flags(Flags::UNDERCURL)));
    assert!(!draws_nothing("   ", Flags::STRIKEOUT));
}

#[test]
fn text_with_a_character_draws_it() {
    assert!(!draws_nothing(" a ", Flags::empty()));
}
