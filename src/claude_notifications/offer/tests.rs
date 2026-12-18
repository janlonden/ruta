//! Tests of what Ruta decides about its offer to turn on Claude Code's notifications in Ruta.

use super::*;
use crate::claude_settings::{self, Problem};

/// Whether the palette makes its offer for the settings file `text`, where `None` is a
/// missing file.
fn offered(text: Option<&str>) -> bool {
    Offer::default()
        .read(Ok(claude_settings::read(text)))
        .is_offered()
}

#[test]
fn the_offer_stands_while_the_key_is_missing_or_auto_and_ruta_s_hook_isn_t_there() {
    assert!(offered(None));
    assert!(offered(Some(r#"{"theme": "dark"}"#)));
    assert!(offered(Some(r#"{"preferredNotifChannel": "auto"}"#)));
    for channel in ["terminal_bell", "iterm2", "notifications_disabled"] {
        let text = format!(r#"{{"preferredNotifChannel": "{channel}"}}"#);
        assert!(!offered(Some(&text)), "{channel}");
    }
    let hooked = claude_settings::hooked(Some(r#"{"preferredNotifChannel": "auto"}"#)).unwrap();
    assert!(!offered(Some(&hooked)));
    assert!(!offered(claude_settings::hooked(None).as_deref()));
}

/// An offer whose settings file lacks the key, with Claude Code seen in a terminal.
fn seen_offer() -> Offer {
    Offer::default()
        .read(Ok(Reading::Offer))
        .claude_code_started()
}

#[test]
fn claude_code_is_the_command_claude_or_a_program_file_in_claudes_versions() {
    let versions = Path::new("/Users/jan/.local/share/claude/versions/2.1.336");
    assert!(is_claude_code("claude", None));
    assert!(is_claude_code("2.1.336", Some(versions)));
    assert!(!is_claude_code("2.1.336", Some(Path::new("/tmp/2.1.336"))));
    assert!(!is_claude_code("2.1.336", None));
    assert!(!is_claude_code("claude-code", None));
}

#[test]
fn the_palette_makes_the_offer_only_once_a_read_finds_it() {
    assert!(!Offer::default().is_offered());
    assert!(Offer::default().read(Ok(Reading::Offer)).is_offered());
    assert!(!Offer::default().read(Ok(Reading::Chosen)).is_offered());
    assert!(
        !Offer::default()
            .read(Ok(Reading::Problem(Problem::NotObject)))
            .is_offered()
    );
}

#[test]
fn the_button_shows_once_claude_code_ran_while_the_file_offers_the_hook_and_until_not_now() {
    assert!(seen_offer().shows_button());
    assert!(!Offer::default().read(Ok(Reading::Offer)).shows_button());
    assert!(!seen_offer().read(Ok(Reading::Chosen)).shows_button());
    assert!(!seen_offer().declined(true).shows_button());
    assert!(seen_offer().declined(true).is_offered());
}

#[test]
fn a_failed_read_keeps_what_ruta_knew_and_says_why() {
    let failed = seen_offer().read(Err("reading the file: permission denied".into()));
    assert!(failed.is_offered());
    assert!(failed.shows_button());
    assert_eq!(
        failed.problem(),
        Some("reading the file: permission denied")
    );
    let unknown = Offer::default().read(Err("reading the file: permission denied".into()));
    assert!(!unknown.is_offered());
    assert_eq!(
        unknown.problem(),
        Some("reading the file: permission denied")
    );
}

#[test]
fn turn_on_that_wrote_the_file_takes_away_the_offer_and_the_problem() {
    let offer = seen_offer()
        .written(Err("permission denied".into()))
        .written(Ok(Reading::Offer));
    assert!(!offer.is_offered());
    assert!(!offer.shows_button());
    assert_eq!(offer.problem(), None);
}

#[test]
fn turn_on_that_wrote_nothing_keeps_the_offer_and_says_why() {
    let offer = seen_offer().written(Ok(Reading::Problem(Problem::NotObject)));
    assert!(offer.is_offered());
    assert_eq!(offer.problem(), Some("It isn't a JSON object."));
    let offer = seen_offer().written(Err("writing the file: permission denied".into()));
    assert!(offer.shows_button());
    assert_eq!(offer.problem(), Some("writing the file: permission denied"));
}

#[test]
fn a_read_that_finds_an_offer_or_a_choice_takes_the_problem_away() {
    let failed = seen_offer().written(Err("permission denied".into()));
    assert_eq!(failed.clone().read(Ok(Reading::Offer)).problem(), None);
    assert_eq!(failed.read(Ok(Reading::Chosen)).problem(), None);
}

#[test]
fn a_read_that_finds_a_file_that_isn_t_a_json_object_says_so_and_offers_nothing() {
    let offer = Offer::default().read(Ok(Reading::Problem(Problem::NotObject)));
    assert_eq!(offer.problem(), Some("It isn't a JSON object."));
    assert!(!offer.is_offered());
    let offer = offer.read(Ok(Reading::Offer));
    assert_eq!(offer.problem(), None);
    assert!(offer.is_offered());
}
