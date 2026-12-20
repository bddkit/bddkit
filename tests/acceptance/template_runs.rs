//! A template file run on its own (#367): each `Examples` row is a synthetic
//! call with a fresh variable scope, and a `secret` cell never shows.

use super::templates::{CONFIG, bddkit, project};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

const SECRET: &str = "Secret-1!";

const AUTH: &str = "Feature: auth
  Scenario Outline: I register a buyer \"{email:text}\" with password \"{password:secret}\"
    Given set variable \"seen\" to \"<<email>>\"
    And set variable \"mine\" to \"<<password>>\"

    Examples:
      | email                 | password  |
      | buyer-<<unique()>>@x.test | Secret-1! |
      | other@x.test          | Secret-1! |

  Scenario: I am logged in
    Given set variable \"x\" to \"1\"

  Scenario: I need {n:uint} things
    Given set variable \"n\" to \"<<n>>\"
";

const BACKGROUND: &str = "Feature: b
  Background:
    Given set variable \"seen\" to \"<<email>>\"

  Scenario Outline: I register a buyer \"{email:text}\" with password \"{password:secret}\"
    Given variable \"seen\" should be equal to \"a@x.test\"

    Examples:
      | email    | password  |
      | a@x.test | Secret-1! |
";

fn with_tests(name: &str, extra: &[(&str, &str)]) -> std::path::PathBuf {
    let mut files = vec![(
        "features/t.feature",
        "Feature: f\n  Scenario: s\n    Given Show all variables\n",
    )];
    files.extend_from_slice(extra);
    project(name, CONFIG, &files)
}

fn started(dir: &Path, events: &str) -> Vec<Value> {
    std::fs::read_to_string(dir.join(events))
        .expect("events")
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event["type"] == "scenario_started")
        .collect()
}

#[test]
fn a_file_argument_runs_the_runnable_templates_and_skips_the_rest() {
    let dir = with_tests("file", &[("steps/auth.feature", AUTH)]);
    let (code, text) = bddkit(
        &["run", "steps/auth.feature", "--events", "ev.ndjson"],
        &dir,
    );
    assert_eq!(code, Some(0), "{text}");
    let names: Vec<String> = started(&dir, "ev.ndjson")
        .iter()
        .map(|event| event["name"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names[0].ends_with("with password \"***\""), "{names:?}");
    assert!(names.contains(&"I am logged in".to_string()), "{names:?}");
    assert!(
        started(&dir, "ev.ndjson")
            .iter()
            .all(|event| event["template"] == true)
    );
    // A test file is not a template run.
    let (_, text) = bddkit(&["run", "--events", "plain.ndjson"], &dir);
    assert!(
        started(&dir, "plain.ndjson")
            .iter()
            .all(|e| e.get("template").is_none()),
        "{text}"
    );
}

#[test]
fn a_line_on_a_template_that_cannot_run_alone_is_exit_2_with_the_reason() {
    let dir = with_tests("line", &[("steps/auth.feature", AUTH)]);
    let line = AUTH
        .lines()
        .position(|l| l.contains("I need"))
        .expect("line")
        + 1;
    let (code, text) = bddkit(&["run", &format!("steps/auth.feature:{line}")], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("Examples"), "{text}");
}

#[test]
fn a_folder_argument_takes_no_templates() {
    let dir = with_tests("folder", &[("steps/auth.feature", AUTH)]);
    let (code, text) = bddkit(&["run", "steps"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no scenario selected"), "{text}");
}

#[test]
fn templates_of_one_file_do_not_see_each_others_variables() {
    let dir = with_tests(
        "leak",
        &[(
            "steps/a.feature",
            "Feature: a\n  Scenario: I set it\n    Given set variable \"leak\" to \"1\"\n  Scenario: I read it\n    Given set variable \"copy\" to \"<<leak>>\"\n",
        )],
    );
    let (code, text) = bddkit(&["run", "steps/a.feature"], &dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("variable \"leak\" is not set"), "{text}");
}

#[test]
fn the_background_reads_a_parameter_alone_and_in_a_call() {
    let dir = with_tests(
        "background",
        &[
            ("steps/auth.feature", BACKGROUND),
            (
                "features/call.feature",
                "Feature: c\n  Scenario: s\n    Given I register a buyer \"a@x.test\" with password \"p\"\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run"], &dir);
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = bddkit(&["run", "steps/auth.feature"], &dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_secret_cell_shows_nowhere() {
    let broken = AUTH.replace(
        "And set variable \"mine\" to \"<<password>>\"",
        "And set variable \"mine\" to \"<<password>>\"\n    And variable \"mine\" should be equal to \"other\"",
    );
    let dir = with_tests("secret", &[("steps/auth.feature", &broken)]);
    let (code, console) = bddkit(
        &[
            "run",
            "steps/auth.feature",
            "--events",
            "ev.ndjson",
            "--junit",
            "j.xml",
        ],
        &dir,
    );
    assert_eq!(code, Some(1), "{console}");
    let (_, listed) = bddkit(&["list", "steps/auth.feature"], &dir);
    let report = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(["report", "ev.ndjson", "-o", "r.html"])
        .current_dir(&dir)
        .output()
        .expect("report");
    assert!(report.status.success());
    for (what, text) in [
        ("console", console),
        ("list", listed),
        (
            "events",
            std::fs::read_to_string(dir.join("ev.ndjson")).expect("events"),
        ),
        (
            "junit",
            std::fs::read_to_string(dir.join("j.xml")).expect("junit"),
        ),
        (
            "html",
            std::fs::read_to_string(dir.join("r.html")).expect("html"),
        ),
    ] {
        assert!(!text.contains(SECRET), "{what} shows the secret:\n{text}");
    }
}

#[test]
fn examples_columns_must_be_the_parameters_and_literals_their_types() {
    let columns = "Feature: a\n  Scenario Outline: I do {n:uint}\n    Given Show all variables\n    Examples:\n      | n | extra |\n      | 1 | 2 |\n";
    let dir = with_tests("columns", &[("steps/a.feature", columns)]);
    let (code, text) = bddkit(&["run", "steps/a.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("extra"), "{text}");

    let typed = "Feature: a\n  Scenario Outline: I do {n:uint}\n    Given Show all variables\n    Examples:\n      | n |\n      | abc |\n";
    let dir = with_tests("types", &[("steps/a.feature", typed)]);
    let (code, text) = bddkit(&["run", "steps/a.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("uint"), "{text}");
}

fn failing(name: &str, template: &str) -> (Option<i32>, String) {
    let dir = with_tests(name, &[("steps/a.feature", template)]);
    bddkit(&["run", "steps/a.feature"], &dir)
}

#[test]
fn a_cell_cannot_read_a_parameter_bound_before_it() {
    let (code, text) = failing(
        "scope",
        "Feature: a\n  Scenario Outline: I pair {password:secret} with {email:text}\n    Given Show all variables\n    Examples:\n      | password | email |\n      | pw1 | <<password>> |\n",
    );
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("variable \"password\" is not set"), "{text}");
    assert!(!text.contains("actual:   pw1"), "{text}");
}

#[test]
fn a_function_in_a_cell_gives_a_value_and_a_wrong_typed_slot_fails_the_row() {
    let ok = "Feature: a\n  Scenario Outline: I use {id:text}\n    Given variable \"id\" should be equal to \"<<id>>\"\n    Examples:\n      | id |\n      | x-<<unique()>>-y |\n";
    // The body compares the parameter with itself: the cell resolved to some value.
    let (code, text) = failing("unique", ok);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("<<unique()>>\" "), "{text}");
    let (code, text) = failing(
        "slot",
        "Feature: a\n  Scenario Outline: I count {n:uint}\n    Given Show all variables\n    Examples:\n      | n |\n      | <<unique()>> |\n",
    );
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("template row"), "{text}");
}

#[test]
fn a_mixed_cell_is_refused_for_a_number_and_accepted_for_text() {
    let (code, text) = failing(
        "mixed",
        "Feature: a\n  Scenario Outline: I count {n:uint}\n    Given Show all variables\n    Examples:\n      | n |\n      | 1<<unique()>> |\n",
    );
    assert_eq!(code, Some(2), "{text}");
    let (code, text) = failing(
        "mixedtext",
        "Feature: a\n  Scenario Outline: I use {e:text}\n    Given Show all variables\n    Examples:\n      | e |\n      | buyer-<<unique()>>@x.test |\n",
    );
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn duplicate_and_missing_columns_are_exit_2() {
    let (code, text) = failing(
        "dup",
        "Feature: a\n  Scenario Outline: I do {n:uint}\n    Given Show all variables\n    Examples:\n      | n | n |\n      | 1 | 2 |\n",
    );
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("repeats"), "{text}");
    let (code, text) = failing(
        "nocol",
        "Feature: a\n  Scenario Outline: I do {n:uint}\n    Given Show all variables\n    Examples:\n      | m |\n      | 1 |\n",
    );
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no column"), "{text}");
}

#[test]
fn a_declared_export_the_body_never_sets_fails_the_row() {
    let (code, text) = failing(
        "export",
        "Feature: a\n  @exports(x)\n  Scenario: I forget\n    Given Show all variables\n",
    );
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("\"x\""), "{text}");
}

#[test]
fn a_standalone_run_refuses_an_exported_parameter_too() {
    let (code, text) = failing(
        "export-param",
        "Feature: a\n  @exports(n)\n  Scenario Outline: I need {n:uint} things\n    Given Show all variables\n\n    Examples:\n      | n |\n      | 1 |\n",
    );
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("@exports(n) names a parameter"), "{text}");
}

#[test]
fn a_row_id_on_a_template_that_cannot_run_alone_is_exit_2_with_the_reason() {
    let dir = with_tests("rowid", &[("steps/auth.feature", AUTH)]);
    let line = AUTH
        .lines()
        .position(|l| l.contains("I need"))
        .expect("line")
        + 1;
    let (code, text) = bddkit(&["run", &format!("steps/auth.feature:{line}#0")], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("Examples"), "{text}");
    // A row of the Outline is selectable by its id.
    let outline = AUTH
        .lines()
        .position(|l| l.contains("I register"))
        .expect("line")
        + 1;
    let (code, text) = bddkit(&["run", &format!("steps/auth.feature:{outline}#1")], &dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_dot_runs_the_tests_beside_the_templates_and_not_the_templates() {
    let dir = with_tests("dot", &[("steps/auth.feature", AUTH)]);
    let (code, text) = bddkit(&["run", ".", "--events", "ev.ndjson"], &dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        started(&dir, "ev.ndjson")
            .iter()
            .all(|e| e.get("template").is_none())
    );
    assert_eq!(started(&dir, "ev.ndjson").len(), 1);
}

#[test]
fn a_bad_outline_cell_names_its_examples_row_and_a_template_body_typo_keeps_its_step_line() {
    let dir = project(
        "rowline",
        CONFIG,
        &[
            (
                "features/a.feature",
                "Feature: f\n  Scenario Outline: s\n    When I sleep <n> seconds\n    Examples:\n      | n   |\n      | 1   |\n      | abc |\n",
            ),
            (
                "steps/t.feature",
                "Feature: t\n  Scenario Outline: I do {n:uint}\n    Given I frobnicate <n>\n    Examples:\n      | n |\n      | 1 |\n      | 2 |\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run", "features/a.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("a.feature:7"), "{text}");
    assert!(
        text.contains("(row of the step at features/a.feature:3)"),
        "{text}"
    );

    let (code, text) = bddkit(&["run", "steps/t.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("t.feature:3"), "{text}");
    assert!(!text.contains("row of the step"), "{text}");
}
