//! `@imports(<name>)` (#415): a template reads the caller's variables it
//! names, and every mismatch is exit 2 or a failed call before a step runs.

use super::templates::{CONFIG, bddkit, project};
use serde_json::Value;

const LOGIN: &str = r#"Feature: session
  @exports(session_id)
  Scenario: I log in as "{name:text}"
    Given set variable "session_id" to "s-<<name>>"

  @imports(session_id)
  Scenario: I see my profile
    Then variable "session_id" should be equal to "s-ada"
"#;

const CALLER: &str =
    "Feature: f\n  Scenario: s\n    When I log in as \"ada\"\n    Then I see my profile\n";

fn run_pair(name: &str, template: &str, caller: &str) -> (Option<i32>, String) {
    let dir = project(
        name,
        CONFIG,
        &[
            ("steps/session.feature", template),
            ("features/f.feature", caller),
        ],
    );
    bddkit(&["run"], &dir)
}

#[test]
fn a_template_reads_the_caller_variable_it_imports() {
    let (code, text) = run_pair("imports-pass", LOGIN, CALLER);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn without_the_tag_the_variable_is_not_set() {
    let plain = LOGIN.replace("  @imports(session_id)\n", "");
    let (code, text) = run_pair("imports-untagged", &plain, CALLER);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("variable \"session_id\" is not set"),
        "{text}"
    );
}

#[test]
fn an_import_the_caller_has_not_set_fails_the_call_before_any_step_runs() {
    let template = "Feature: s\n  @imports(session_id)\n  Scenario: I see my profile\n    Given set variable \"ran\" to \"yes\"\n";
    let caller = "Feature: f\n  Scenario: s\n    When I see my profile\n";
    let dir = project(
        "imports-unset",
        CONFIG,
        &[
            ("steps/session.feature", template),
            ("features/f.feature", caller),
        ],
    );
    let events = dir.join("events.ndjson");
    let (code, text) = bddkit(&["run", "--events", events.to_str().expect("utf8")], &dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("declared import \"session_id\""), "{text}");
    let stream = std::fs::read_to_string(&events).expect("stream");
    assert!(stream.contains("\"failure_kind\":\"input\""), "{stream}");
}

#[test]
fn a_change_the_template_makes_to_an_import_does_not_reach_the_caller() {
    let template = "Feature: s\n  @imports(k)\n  Scenario: I change k\n    Given set variable \"k\" to \"inner\"\n";
    let caller = "Feature: f\n  Scenario: s\n    Given set variable \"k\" to \"outer\"\n    When I change k\n    Then variable \"k\" should be equal to \"outer\"\n";
    let (code, text) = run_pair("imports-no-flow-back", template, caller);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_template_in_the_middle_imports_what_the_inner_one_needs() {
    let template = "Feature: s\n  @imports(k)\n  Scenario: I check k\n    Then variable \"k\" should be equal to \"v\"\n\n  @imports(k)\n  Scenario: I check k twice\n    When I check k\n";
    let caller = "Feature: f\n  Scenario: s\n    Given set variable \"k\" to \"v\"\n    When I check k twice\n";
    let (code, text) = run_pair("imports-nested", template, caller);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn the_secret_mark_of_the_caller_variable_travels_into_the_template() {
    // A value this short never joins the redactor's set, so only the mark
    // hides it where the template's step reads `<<pw>>`.
    let dir = project(
        "imports-mark",
        "paths: [features]\nmacro_paths: [macros.yaml]\ntemplates: [steps]\nresources:\n  api: {}\n",
        &[
            (
                "macros.yaml",
                "- step: I hold {pw:secret}\n  do:\n    - Show all variables\n  exports: [pw]\n",
            ),
            (
                "steps/use.feature",
                "Feature: u\n  @imports(pw)\n  Scenario: I use it\n    Given set variable \"copy\" to \"<<pw>>\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I hold \"zq9\"\n    And I use it\n",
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

#[test]
fn a_refused_tag_is_exit_2_with_the_templates_file_and_line() {
    let cases = [
        ("imports-empty", "@imports()", "empty name"),
        ("imports-glob", "@imports(a_*)", "is a glob"),
        (
            "imports-param",
            "@imports(x)",
            "is a parameter or the @docstring variable",
        ),
    ];
    for (name, tag, reason) in cases {
        let template = format!(
            "Feature: s\n  {tag}\n  Scenario: I send {{x:text}}\n    Given Show all variables\n"
        );
        let (code, text) = run_pair(name, &template, CALLER);
        assert_eq!(code, Some(2), "{name}: {text}");
        assert!(text.contains(reason), "{name}: {text}");
        assert!(text.contains("session.feature:3"), "{name}: {text}");
    }
}

#[test]
fn a_standalone_run_takes_the_import_from_the_examples_column() {
    let template = "Feature: s\n  @imports(k)\n  Scenario Outline: I check k\n    Then variable \"k\" should be equal to \"v\"\n\n    Examples:\n      | k |\n      | v |\n";
    let dir = project(
        "imports-alone",
        CONFIG,
        &[
            ("steps/session.feature", template),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given Show all variables\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/session.feature"], &dir);
    assert_eq!(code, Some(0), "{text}");
    let without = template.replace("| k |", "| z |");
    let dir = project(
        "imports-alone-missing",
        CONFIG,
        &[
            ("steps/session.feature", &without),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given Show all variables\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/session.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no column for <k>"), "{text}");
}

#[test]
fn steps_list_shows_the_imports() {
    let dir = project(
        "imports-list",
        CONFIG,
        &[
            ("steps/session.feature", LOGIN),
            ("features/f.feature", CALLER),
        ],
    );
    let (code, text) = bddkit(&["steps", "list", "templates", "--json"], &dir);
    assert_eq!(code, Some(0), "{text}");
    let rows: Value = serde_json::from_str(&text).expect("json");
    let call = rows
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["template"] == "I see my profile"))
        .expect("the row");
    assert_eq!(call["imports"], serde_json::json!(["session_id"]), "{text}");
}

#[test]
fn an_import_is_bound_before_the_background_and_a_missing_one_fails_before_it() {
    let template = "Feature: s\n  Background:\n    Then variable \"nope\" should be equal to \"x\"\n\n  @imports(k)\n  Scenario: I use k\n    Given Show all variables\n";
    let caller = "Feature: f\n  Scenario: s\n    When I use k\n";
    let (code, text) = run_pair("imports-before-bg", template, caller);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("declared import \"k\""), "{text}");
    assert!(!text.contains("nope"), "{text}");
    assert!(
        text.contains("(template steps/session.feature:6)"),
        "{text}"
    );
    let reads = "Feature: s\n  Background:\n    Then variable \"k\" should be equal to \"v\"\n\n  @imports(k)\n  Scenario: I use k\n    Given Show all variables\n";
    let caller =
        "Feature: f\n  Scenario: s\n    Given set variable \"k\" to \"v\"\n    When I use k\n";
    let (code, text) = run_pair("imports-bg-reads", reads, caller);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn an_import_named_like_the_docstring_variable_is_exit_2() {
    let template = "Feature: s\n  @docstring(body)\n  @imports(body)\n  Scenario: I send it with:\n    Given Show all variables\n";
    let (code, text) = run_pair("imports-docstring-clash", template, CALLER);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("session.feature:4"), "{text}");
}

#[test]
fn imports_and_exports_may_share_a_name_and_a_glob_does_not_return_an_import() {
    let named = "Feature: s\n  @imports(k)\n  @exports(k)\n  Scenario: I change k\n    Given set variable \"k\" to \"inner\"\n";
    let caller = "Feature: f\n  Scenario: s\n    Given set variable \"k\" to \"outer\"\n    When I change k\n    Then variable \"k\" should be equal to \"inner\"\n";
    let (code, text) = run_pair("imports-share-name", named, caller);
    assert_eq!(code, Some(0), "{text}");
    let glob = named.replace("@exports(k)", "@exports(*)");
    let caller = caller.replace("\"inner\"\n", "\"outer\"\n");
    let (code, text) = run_pair("imports-glob-skips", &glob, &caller);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_template_with_imports_and_no_examples_does_not_run_on_its_own() {
    let template = "Feature: s\n  @imports(k)\n  Scenario: I use k\n    Given Show all variables\n";
    let dir = project(
        "imports-not-runnable",
        CONFIG,
        &[
            ("steps/session.feature", template),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given Show all variables\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/session.feature:3"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("imports"), "{text}");
}
