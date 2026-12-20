//! `@exports` of a template never returns a parameter (#398): an explicit name
//! is exit 2 when the catalog loads, a glob skips parameters, and a secret mark
//! a nested macro left on a variable still travels with the export.

use super::templates::{CONFIG, SHOW, bddkit, project, run};
use serde_json::Value;

const PARAM: &str = "Feature: k\n  @exports(email)\n  Scenario: I keep the email {email:text}\n    Given Show all variables\n";

#[test]
fn exporting_a_parameter_by_name_is_exit_two_naming_the_template_and_the_line() {
    let dir = project(
        "export-param",
        CONFIG,
        &[("steps/k.feature", PARAM), ("features/f.feature", SHOW)],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("k.feature:3"), "{text}");
    assert!(
        text.contains("@exports(email) names a parameter of \"I keep the email {email:text}\""),
        "{text}"
    );

    // `doctor` shows the same refusal as a failed row.
    let (code, text) = bddkit(&["doctor"], &dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("k.feature:3"), "{text}");
    assert!(text.contains("@exports(email)"), "{text}");
}

#[test]
fn a_glob_export_leaves_the_parameters_and_the_doc_string_out() {
    let dir = project(
        "export-glob",
        CONFIG,
        &[
            (
                "steps/k.feature",
                "Feature: k\n  @exports(*)\n  @docstring(body)\n  Scenario: I keep the email {email:text}\n    Given set variable \"made\" to \"<<email>>\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given set variable \"email\" to \"mine\"\n    And set variable \"body\" to \"mine\"\n    When I keep the email \"theirs\"\n      \"\"\"\n      doc\n      \"\"\"\n    Then variable \"made\" should be equal to \"theirs\"\n    And variable \"email\" should be equal to \"mine\"\n    And variable \"body\" should be equal to \"mine\"\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn an_explicit_export_of_the_doc_string_variable_is_exit_two() {
    let dir = project(
        "export-doc",
        CONFIG,
        &[
            (
                "steps/k.feature",
                "Feature: k\n  @exports(body)\n  @docstring(body)\n  Scenario: I keep a body\n    Given Show all variables\n",
            ),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("@exports(body) names a parameter"), "{text}");
}

#[test]
fn the_secret_mark_a_macro_left_on_an_exported_variable_travels_to_the_caller() {
    // A value this short never joins the redactor's set, so only the mark hides
    // it where a later step reads `<<pw>>` (`step_started.vars`). `pw` is the
    // macro's parameter, not the template's, so exporting it stays legal.
    let dir = project(
        "mark",
        "paths: [features]\nmacro_paths: [macros.yaml]\ntemplates: [steps]\nresources:\n  api: {}\n",
        &[
            (
                "macros.yaml",
                "- step: I hold {pw:secret}\n  do:\n    - Show all variables\n  exports: [pw]\n",
            ),
            (
                "steps/keep.feature",
                "Feature: k\n  @exports(pw)\n  Scenario: I keep a password\n    Given I hold \"zq9\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I keep a password\n    And set variable \"copy\" to \"<<pw>>\"\n",
            ),
        ],
    );
    let events = dir.join("events.ndjson");
    let (code, text) = bddkit(
        &[
            "run",
            "--evidence",
            "--events",
            events.to_str().expect("utf8"),
        ],
        &dir,
    );
    assert_eq!(code, Some(0), "{text}");
    let stream = std::fs::read_to_string(&events).expect("stream");
    let copy = stream
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("json"))
        .find(|e| {
            e["type"] == "step_started"
                && e["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("set variable \"copy\""))
        })
        .expect("the copy step");
    assert_eq!(copy["vars"], serde_json::json!([["pw", "***"]]), "{copy}");
}
