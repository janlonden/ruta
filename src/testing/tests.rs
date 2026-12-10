//! Tests of what the tests of every area share.

use super::*;

#[test]
fn a_test_of_generated_cases_runs_the_small_count_unless_the_variable_asks_for_all() {
    assert_eq!(cases_when(None, 100, 3000), 100);
    assert_eq!(cases_when(Some("all"), 100, 3000), 3000);
    assert_eq!(cases_when(Some("1"), 100, 3000), 100);
    assert_eq!(cases_when(Some(""), 100, 3000), 100);
}
