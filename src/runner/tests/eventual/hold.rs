//! `hold`: every attempt must pass for the whole period. The clock is paused,
//! so the elapsed time is exact.

use super::*;

/// A one-second hold checked every 400 ms: attempts at 0, 400, 800 and 1000 ms.
async fn hold(replies: &str) -> (FileResult, std::time::Duration) {
    let started = Instant::now();
    let feature = format!(
        r#"
Feature: hold
  Scenario: held
    Given I expect the next assertion to hold for "1" seconds, checking every "400" milliseconds
    Then the echo answers by attempt:
      """
      {replies}
      """
    Then variable "echo_attempt" should be equal to "4"
"#
    );
    let result = run_with_echo(&feature, MacroCatalog::default()).await;
    (result, started.elapsed())
}

const PASS: &str = r#"{"status":"passed"}"#;
const MISS: &str = r#"{"status":"not_yet"}"#;

#[tokio::test(start_paused = true)]
async fn holds_for_the_whole_period_and_checks_once_more_at_its_end() {
    let (result, elapsed) = hold(&format!("[{PASS}]")).await;

    // The variable is the last attempt's, so there were exactly four.
    assert_eq!(result.failed(), 0, "{:?}", result.scenarios[0].failure);
    assert_eq!(elapsed, std::time::Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn the_first_miss_ends_it_on_any_attempt() {
    for (passes, held) in [(0, "0.0"), (1, "0.4"), (3, "1.0")] {
        for miss in [MISS, r#"{"status":"fatal"}"#] {
            let replies = format!("[{}{miss},{PASS}]", format!("{PASS},").repeat(passes));
            let (result, _) = hold(&replies).await;

            let failure = result.scenarios[0].failure.clone().expect("must fail");
            let n = passes + 1;
            let expected = format!("held {held} s of 1 s, failed on attempt {n}: attempt {n}");
            assert!(failure.contains(&expected), "{expected:?} in {failure}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_pass_that_is_later_missed_publishes_nothing() {
    let result = run_with_echo(
        r#"
Feature: hold
  Scenario: held
    Given I expect the next assertion to hold for "1" seconds
    Then the echo answers by attempt:
      """
      [{"status":"passed"},{"status":"not_yet"}]
      """
  Scenario: after
    Then variable "echo_attempt" should be equal to "1"
"#,
        MacroCatalog::default(),
    )
    .await;

    let failure = result.scenarios[1].failure.clone().expect("never set");
    assert!(failure.contains("echo_attempt"), "{failure}");
    assert!(!failure.contains("Expected"), "{failure}");
}

#[tokio::test(start_paused = true)]
async fn a_variable_assertion_holds_or_fails_at_once() {
    for (expected, seconds, failed) in [("1", 2, 0), ("2", 0, 1)] {
        let started = Instant::now();
        let feature = format!(
            r#"
Feature: hold
  Scenario: variable
    Given set variable "a" to "1"
    And I expect the next assertion to hold for "2" seconds
    Then variable "a" should be equal to "{expected}"
"#
        );
        let result = run(&feature, Registry::new().unwrap()).await;

        assert_eq!(result.failed(), failed, "{:?}", result.scenarios[0].failure);
        assert_eq!(started.elapsed(), std::time::Duration::from_secs(seconds));
    }
}

#[tokio::test(start_paused = true)]
async fn zero_seconds_and_an_interval_over_the_period_are_refused() {
    for (prefix, expected) in [
        (r#"for "0" seconds"#, "must be positive"),
        (
            r#"for "1" seconds, checking every "2000" milliseconds"#,
            "must not exceed",
        ),
    ] {
        let feature = format!(
            r"
Feature: hold
  Scenario: refused
    Given I expect the next assertion to hold {prefix}
"
        );
        let failure = failure(&feature, Registry::new().unwrap()).await;

        assert!(failure.contains(expected), "{expected:?} in {failure}");
    }
}
