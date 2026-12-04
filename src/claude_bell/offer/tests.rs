//! Tests of what Ruta decides about its offer to turn on Claude Code's bell.

use super::*;
use crate::claude_settings::Problem;

/// An offer whose settings file lacks the key, with Claude Code seen in a terminal.
fn seen_offer() -> Offer {
    Offer::default()
        .read(Some(Reading::Offer))
        .claude_code_started()
}

#[test]
fn the_answers_are_turn_on_then_not_now() {
    assert_eq!(ANSWERS, ["Turn on", "Not now"]);
    assert_eq!(Answer::at(0), Some(Answer::TurnOn));
    assert_eq!(Answer::at(1), Some(Answer::NotNow));
    assert_eq!(Answer::at(2), None);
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
fn the_palette_offers_the_bell_only_once_a_read_finds_the_key_missing_or_auto() {
    assert!(!Offer::default().is_offered());
    assert!(Offer::default().read(Some(Reading::Offer)).is_offered());
    assert!(!Offer::default().read(Some(Reading::Chosen)).is_offered());
    assert!(
        !Offer::default()
            .read(Some(Reading::Problem(Problem::NotObject)))
            .is_offered()
    );
}

#[test]
fn the_pill_shows_once_claude_code_ran_while_the_file_offers_the_bell_and_until_not_now() {
    assert!(seen_offer().shows_pill());
    assert!(!Offer::default().read(Some(Reading::Offer)).shows_pill());
    assert!(!seen_offer().read(Some(Reading::Chosen)).shows_pill());
    assert!(!seen_offer().declined(true).shows_pill());
    assert!(seen_offer().declined(true).is_offered());
}

#[test]
fn a_failed_read_keeps_what_ruta_knew() {
    let offer = seen_offer().written(Err("permission denied".into()));
    assert_eq!(offer.clone().read(None), offer);
}

#[test]
fn turn_on_that_wrote_the_file_takes_away_the_offer_and_the_problem() {
    let offer = seen_offer()
        .written(Err("permission denied".into()))
        .written(Ok(Reading::Offer));
    assert!(!offer.is_offered());
    assert!(!offer.shows_pill());
    assert_eq!(offer.problem(), None);
}

#[test]
fn turn_on_that_wrote_nothing_keeps_the_offer_and_says_why() {
    let offer = seen_offer().written(Ok(Reading::Problem(Problem::NotObject)));
    assert!(offer.is_offered());
    assert_eq!(offer.problem(), Some("It isn't a JSON object."));
    let offer = seen_offer().written(Err("writing the file: permission denied".into()));
    assert!(offer.shows_pill());
    assert_eq!(offer.problem(), Some("writing the file: permission denied"));
}

#[test]
fn a_read_that_finds_an_offer_or_a_choice_takes_the_problem_away() {
    let failed = seen_offer().written(Err("permission denied".into()));
    assert_eq!(failed.clone().read(Some(Reading::Offer)).problem(), None);
    assert_eq!(failed.read(Some(Reading::Chosen)).problem(), None);
}

#[test]
fn a_read_that_finds_a_file_that_isn_t_a_json_object_says_so_and_offers_nothing() {
    let offer = Offer::default().read(Some(Reading::Problem(Problem::NotObject)));
    assert_eq!(offer.problem(), Some("It isn't a JSON object."));
    assert!(!offer.is_offered());
    let offer = offer.read(Some(Reading::Offer));
    assert_eq!(offer.problem(), None);
    assert!(offer.is_offered());
}
