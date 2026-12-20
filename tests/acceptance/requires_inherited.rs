//! `@requires` of a template or an included scenario is the caller's (#368).

use super::templates::{CONFIG, project};
use std::path::Path;
use std::process::Command;

const KEY: &str = "KEY_FILE_368";
const HAS_KEY: &str = "Feature: lib\n  @requires(env:KEY_FILE_368)\n  Scenario: I have the key\n    Given set variable \"k\" to \"1\"\n";
const TEST: &str = "Feature: t\n  Scenario: needs the key\n    Given I have the key\n";

fn bddkit(dir: &Path, args: &[&str], set: bool) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bddkit"));
    command
        .args(args)
        .args(["--config", "cfg.yaml"])
        .current_dir(dir)
        .env_remove("BDDKIT_FAIL_ON_SKIP")
        .env_remove(KEY);
    if set {
        command.env(KEY, "x");
    }
    let out = command.output().expect("run bddkit");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

#[test]
fn a_template_requirement_skips_the_caller_and_names_the_call() {
    let files = [("steps/key.feature", HAS_KEY), ("features/t.feature", TEST)];
    let dir = project("tpl", CONFIG, &files);
    let via = "requires env KEY_FILE_368 (not set) via \"I have the key\", features/t.feature:3";

    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(via), "{text}");
    assert!(text.contains("skipped: 1"), "{text}");

    let (_, listed) = bddkit(&dir, &["list"], false);
    assert!(listed.contains(&format!("(skip: {via})")), "{listed}");

    let (code, text) = bddkit(&dir, &["run", "--fail-on-skip"], false);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("SKIP requires env KEY_FILE_368 (not set)"),
        "{text}"
    );

    let (code, text) = bddkit(&dir, &["run"], true);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("skipped"), "{text}");
}

#[test]
fn a_requirement_goes_through_template_include_and_macro_chains() {
    let outer =
        "Feature: lib\n  Scenario: I go through\n    Given I include \"../inc/deep.feature\"\n";
    let deep = "Feature: deep\n  @requires(env:KEY_FILE_368)\n  Scenario: deep\n    Given set variable \"k\" to \"1\"\n";
    let caller = "Feature: t\n  Scenario: through\n    Given I go through\n  Scenario: direct\n    Given I include \"../inc/deep.feature\"\n";
    let dir = project(
        "chain",
        CONFIG,
        &[
            ("steps/outer.feature", outer),
            ("inc/deep.feature", deep),
            ("features/t.feature", caller),
        ],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("skipped: 2"), "{text}");
    assert!(
        text.contains("via \"I go through\", features/t.feature:3"),
        "{text}"
    );
    assert!(
        text.contains("via \"I include \"../inc/deep.feature\"\", features/t.feature:5"),
        "{text}"
    );
    let (code, text) = bddkit(&dir, &["run"], true);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("skipped"), "{text}");
}

#[test]
fn only_the_row_that_calls_the_template_is_skipped() {
    let steps = "Feature: lib\n  @requires(env:KEY_FILE_368)\n  Scenario: I use the key\n    Given set variable \"k\" to \"1\"\n  Scenario: I use nothing\n    Given set variable \"k\" to \"1\"\n";
    let caller = "Feature: t\n  Scenario Outline: row <n>\n    Given I use <what>\n    Examples:\n      | n | what    |\n      | 1 | the key |\n      | 2 | nothing |\n";
    let dir = project(
        "rows",
        CONFIG,
        &[("steps/lib.feature", steps), ("features/t.feature", caller)],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("skipped: 1"), "{text}");
    let (_, listed) = bddkit(&dir, &["list"], false);
    assert!(
        listed.contains(
            "[1, the key]  (skip: requires env KEY_FILE_368 (not set) via \"I use the key\", features/t.feature:3)"
        ),
        "{listed}"
    );
    assert!(listed.contains("[2, nothing]\n"), "{listed}");
}

#[test]
fn a_call_in_the_background_skips_every_scenario_and_a_malformed_tag_is_exit_2() {
    let caller = "Feature: t\n  Background:\n    Given I have the key\n  Scenario: a\n    Given set variable \"a\" to \"1\"\n  Scenario: b\n    Given set variable \"a\" to \"1\"\n";
    let dir = project(
        "bg",
        CONFIG,
        &[
            ("steps/key.feature", HAS_KEY),
            ("features/t.feature", caller),
        ],
    );
    let (_, text) = bddkit(&dir, &["run"], false);
    assert!(text.contains("skipped: 2"), "{text}");

    let bad = "Feature: lib\n  @requires(nope)\n  Scenario: I have the key\n    Given set variable \"k\" to \"1\"\n";
    let dir = project(
        "bad",
        CONFIG,
        &[("steps/key.feature", bad), ("features/t.feature", TEST)],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("@requires(nope)"), "{text}");
}

#[test]
fn a_secret_argument_of_the_call_is_hidden_in_the_reason() {
    let steps = "Feature: lib\n  @requires(env:KEY_FILE_368)\n  Scenario: I log in with {pw:secret}\n    Given set variable \"k\" to \"1\"\n";
    let caller = "Feature: t\n  Scenario: s\n    Given I log in with \"hunter2-literal\"\n";
    let dir = project(
        "secret",
        CONFIG,
        &[
            ("steps/login.feature", steps),
            ("features/t.feature", caller),
        ],
    );
    let (_, listed) = bddkit(&dir, &["list"], false);
    assert!(listed.contains("via \"I log in with \"***\"\""), "{listed}");
    assert!(!listed.contains("hunter2-literal"), "{listed}");
    let (_, text) = bddkit(&dir, &["run"], false);
    assert!(!text.contains("hunter2-literal"), "{text}");
}

#[test]
fn an_included_outline_passes_on_the_requirement_of_the_template_it_calls() {
    let steps = "Feature: lib\n  @requires(env:KEY_FILE_368)\n  Scenario: I use the key\n    Given set variable \"k\" to \"1\"\n";
    let one = "Feature: inc\n  Scenario Outline: uses <what>\n    Given I use <what>\n    Examples:\n      | what    |\n      | the key |\n";
    let caller = "Feature: t\n  Scenario: plain\n    Given I include \"../inc/one.feature\"\n";
    let dir = project(
        "outline",
        CONFIG,
        &[
            ("steps/key.feature", steps),
            ("inc/one.feature", one),
            ("features/t.feature", caller),
        ],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("skipped: 1"), "{text}");
}

#[test]
fn a_malformed_tag_on_an_included_scenario_is_exit_2() {
    let bad =
        "Feature: inc\n  @requires(nope)\n  Scenario: s\n    Given set variable \"k\" to \"1\"\n";
    let caller = "Feature: t\n  Scenario: s\n    Given I include \"../inc/bad.feature\"\n";
    let dir = project(
        "badinc",
        CONFIG,
        &[("inc/bad.feature", bad), ("features/t.feature", caller)],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("@requires(nope)"), "{text}");
}

#[test]
fn a_macro_and_a_rule_level_tag_pass_it_on_and_a_commented_out_call_does_not() {
    let config = "paths: [features]\ntemplates: [steps]\nmacro_paths: [macros.yaml]\nresources:\n  api: {}\n";
    let macros = "- step: 'I go via the macro'\n  do:\n    - I include \"inc/deep.feature\"\n";
    let deep = "Feature: deep\n  @requires(env:KEY_FILE_368)\n  Scenario: deep\n    Given set variable \"k\" to \"1\"\n";
    let rule = "Feature: lib\n  @requires(env:KEY_FILE_368)\n  Rule: guarded\n    Scenario: I use the rule key\n      Given set variable \"k\" to \"1\"\n";
    let caller = "Feature: t\n  Scenario: macro\n    Given I go via the macro\n  Scenario: rule\n    Given I use the rule key\n  Scenario: commented out\n    # Given I use the rule key\n    Given set variable \"a\" to \"1\"\n";
    let dir = project(
        "macro",
        config,
        &[
            ("macros.yaml", macros),
            ("inc/deep.feature", deep),
            ("steps/rule.feature", rule),
            ("features/t.feature", caller),
        ],
    );
    let (code, text) = bddkit(&dir, &["run"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("skipped: 2"), "{text}");
    assert!(text.contains("features/t.feature — scenarios: 1"), "{text}");

    let (code, text) = bddkit(&dir, &["doctor"], false);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("requires env KEY_FILE_368\n      not set\n      features/t.feature"),
        "{text}"
    );
    let (_, listed) = bddkit(&dir, &["list", "--json"], false);
    assert!(!listed.contains("@requires"), "{listed}");
    assert!(!listed.contains("\"tags\":[\""), "{listed}");
}
