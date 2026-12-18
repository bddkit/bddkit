//! The `${VAR}` operators of `expand_env`.
use super::*;

fn expand(src: &str, pairs: &[(&str, &str)]) -> Result<String> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    expand_env(src, &map, None, None)
}

#[test]
fn dollar_dollar_is_a_literal_dollar_sign() {
    assert_eq!(
        expand("$${NOT_A_VAR}", &[]).expect("parses"),
        "${NOT_A_VAR}"
    );
}

#[test]
fn bare_dollar_var_without_braces_behaves_like_braced_form() {
    let out = expand("$FOO", &[("FOO", "bar")]).expect("FOO is set");
    assert_eq!(out, "bar");
}

#[test]
fn bare_dollar_var_without_braces_errors_when_unset() {
    let err = expand("$FOO", &[]).expect_err("FOO is not set");
    assert!(err.to_string().contains("FOO"), "{err}");
}

#[test]
fn colon_dash_uses_default_when_unset() {
    assert_eq!(expand("${FOO:-fallback}", &[]).expect("parses"), "fallback");
}

#[test]
fn colon_dash_uses_default_when_set_but_empty() {
    assert_eq!(
        expand("${FOO:-fallback}", &[("FOO", "")]).expect("parses"),
        "fallback"
    );
}

#[test]
fn colon_dash_uses_value_when_set_and_nonempty() {
    assert_eq!(
        expand("${FOO:-fallback}", &[("FOO", "real")]).expect("parses"),
        "real"
    );
}

#[test]
fn dash_uses_default_only_when_unset() {
    assert_eq!(expand("${FOO-fallback}", &[]).expect("parses"), "fallback");
}

#[test]
fn dash_passes_through_empty_value_unchanged() {
    assert_eq!(
        expand("${FOO-fallback}", &[("FOO", "")]).expect("parses"),
        ""
    );
}

#[test]
fn colon_question_errors_when_unset_with_custom_message() {
    let err = expand("${FOO:?custom message}", &[]).expect_err("FOO is not set");
    assert_eq!(err.to_string(), "custom message");
}

#[test]
fn colon_question_errors_when_set_but_empty() {
    let err = expand("${FOO:?custom message}", &[("FOO", "")]).expect_err("FOO is empty");
    assert_eq!(err.to_string(), "custom message");
}

#[test]
fn colon_question_with_empty_message_falls_back_to_default_message() {
    let err = expand("${FOO:?}", &[]).expect_err("FOO is not set");
    assert_eq!(
        err.to_string(),
        "environment variable FOO is not set but is referenced in the config"
    );
}

#[test]
fn colon_question_passes_through_value_when_set_and_nonempty() {
    assert_eq!(
        expand("${FOO:?msg}", &[("FOO", "real")]).expect("parses"),
        "real"
    );
}

#[test]
fn question_errors_only_when_unset() {
    let err = expand("${FOO?custom message}", &[]).expect_err("FOO is not set");
    assert_eq!(err.to_string(), "custom message");
}

#[test]
fn question_passes_through_empty_value_without_error() {
    assert_eq!(
        expand("${FOO?custom message}", &[("FOO", "")]).expect("FOO is set to empty"),
        ""
    );
}

#[test]
fn colon_plus_uses_alt_when_set_and_nonempty() {
    assert_eq!(
        expand("${FOO:+alt}", &[("FOO", "real")]).expect("parses"),
        "alt"
    );
}

#[test]
fn colon_plus_is_empty_when_unset() {
    assert_eq!(expand("${FOO:+alt}", &[]).expect("parses"), "");
}

#[test]
fn colon_plus_is_empty_when_set_but_empty() {
    assert_eq!(expand("${FOO:+alt}", &[("FOO", "")]).expect("parses"), "");
}

#[test]
fn plus_uses_alt_when_set_even_if_empty() {
    assert_eq!(expand("${FOO+alt}", &[("FOO", "")]).expect("parses"), "alt");
}

#[test]
fn plus_is_empty_when_unset() {
    assert_eq!(expand("${FOO+alt}", &[]).expect("parses"), "");
}

#[test]
fn real_process_env_wins_over_env_map() {
    // PATH is guaranteed to be set in any process — no need to mutate
    // the real environment to prove precedence: if the map won, the
    // result would match the fake value below.
    let out = expand("${PATH}", &[("PATH", "definitely_not_the_real_path")])
        .expect("PATH is set in the real environment");
    assert_ne!(out, "definitely_not_the_real_path");
}
