//! Step templates (#365): a scenario of a file under `templates` is a step,
//! called by its name; the registry refuses what cannot be told apart.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A project of `files` written under a fresh folder, with `cfg.yaml` as given.
pub(super) fn project(name: &str, config: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bddkit-templates-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }
    std::fs::write(dir.join("cfg.yaml"), config).expect("write config");
    dir
}

pub(super) const CONFIG: &str = "paths: [features]\ntemplates: [steps]\nresources:\n  api: {}\n";
pub(super) const SHOW: &str = "Feature: f\n  Scenario: s\n    Given Show all variables\n";

pub(super) fn bddkit(args: &[&str], dir: &Path) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(args)
        .args(["--config", "cfg.yaml"])
        .current_dir(dir)
        .env_remove("BDDKIT_TEMPLATES")
        .env_remove("BDDKIT_PATHS")
        .output()
        .expect("run bddkit");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

pub(super) fn run(dir: &Path) -> (Option<i32>, String) {
    bddkit(&["run"], dir)
}

const LOGIN: &str = "Feature: auth\n  Background:\n    Given set variable \"background\" to \"yes\"\n  @exports(buyer_id,secret_*)\n  Scenario: I am logged in as a buyer\n    Given set variable \"buyer_id\" to \"b-1\"\n    And set variable \"secret_token\" to \"s3cr3t-value\"\n    And set variable \"private\" to \"hidden\"\n    And variable \"background\" should be equal to \"yes\"\n";

#[test]
fn a_template_is_called_by_its_name_and_only_exports_come_back() {
    let dir = project(
        "call",
        CONFIG,
        &[
            ("steps/auth.feature", LOGIN),
            (
                "features/orders.feature",
                "Feature: orders\n  Scenario: s\n    Given set variable \"mine\" to \"1\"\n    When I am logged in as a buyer\n    Then variable \"buyer_id\" should be equal to \"b-1\"\n    And variable \"mine\" should be equal to \"1\"\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "{text}");

    // `private` is not exported.
    let hidden = project(
        "hidden",
        CONFIG,
        &[
            ("steps/auth.feature", LOGIN),
            (
                "features/orders.feature",
                "Feature: orders\n  Scenario: s\n    When I am logged in as a buyer\n    Then variable \"private\" should be equal to \"hidden\"\n",
            ),
        ],
    );
    let (code, text) = run(&hidden);
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn the_callers_variables_are_invisible_inside_a_template() {
    let dir = project(
        "isolation",
        CONFIG,
        &[
            (
                "steps/inner.feature",
                "Feature: t\n  Scenario: I look inside\n    Then variable \"caller_only\" should be equal to \"x\"\n",
            ),
            (
                "features/a.feature",
                "Feature: a\n  Scenario: s\n    Given set variable \"caller_only\" to \"x\"\n    When I look inside\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("caller_only"), "{text}");
    assert!(text.contains("inner.feature"), "{text}");
}

#[test]
fn a_call_is_one_step_with_the_template_steps_nested_under_it() {
    let dir = project(
        "stream",
        CONFIG,
        &[
            ("steps/auth.feature", LOGIN),
            (
                "features/orders.feature",
                "Feature: orders\n  Scenario: s\n    When I am logged in as a buyer\n",
            ),
        ],
    );
    let events = dir.join("events.ndjson");
    let (code, text) = bddkit(&["run", "--events", events.to_str().expect("utf8")], &dir);
    assert_eq!(code, Some(0), "{text}");
    let stream: Vec<Value> = std::fs::read_to_string(&events)
        .expect("stream")
        .lines()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    let started: Vec<&Value> = stream
        .iter()
        .filter(|e| e["type"] == "step_started")
        .collect();
    let call = started
        .iter()
        .find(|e| e["text"] == "I am logged in as a buyer")
        .expect("the call");
    assert_eq!(call["role"], "call", "{call}");
    assert_eq!(call["definition"]["kind"], "template", "{call}");
    assert_eq!(call["definition"]["line"], 5, "{call}");
    let nested = started.iter().filter(|e| e.get("parent").is_some()).count();
    // The Background step and the four steps of the body.
    assert_eq!(nested, 5, "{started:?}");
}

#[test]
fn templates_and_tests_may_not_overlap() {
    for (name, config) in [
        (
            "same",
            "paths: [steps]\ntemplates: [steps]\nresources:\n  api: {}\n",
        ),
        (
            "inside",
            "paths: [.]\ntemplates: [steps]\nresources:\n  api: {}\n",
        ),
    ] {
        let dir = project(
            name,
            config,
            &[
                ("steps/auth.feature", LOGIN),
                ("features/orders.feature", SHOW),
            ],
        );
        let (code, text) = run(&dir);
        assert_eq!(code, Some(2), "{name}: {text}");
        assert!(
            text.contains("steps") && text.contains("overlap"),
            "{name}: {text}"
        );
        let (code, text) = bddkit(&["doctor"], &dir);
        assert_eq!(code, Some(1), "{name}: {text}");
    }
    // The flag counts as a `templates` entry like the config's own.
    let dir = project(
        "flag",
        CONFIG,
        &[("steps/auth.feature", LOGIN), ("features/f.feature", SHOW)],
    );
    let (code, text) = bddkit(&["run", "--templates", "features"], &dir);
    assert_eq!(code, Some(2), "{text}");
}

#[test]
fn the_same_name_twice_or_a_name_a_builtin_matches_is_exit_two_naming_both_places() {
    let one = "Feature: a\n  Scenario: I do it\n    Given Show all variables\n";
    let twice = project(
        "twice",
        CONFIG,
        &[
            ("steps/a.feature", one),
            ("steps/b.feature", one),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = run(&twice);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("a.feature:2") && text.contains("b.feature:2"),
        "{text}"
    );

    let builtin = project(
        "builtin",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: variable \"{name}\" should be equal to \"{value}\"\n    Given Show all variables\n",
            ),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = run(&builtin);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("a.feature:2") && text.contains("conflicts with builtin step"),
        "{text}"
    );
}

#[test]
fn a_broken_template_name_is_exit_two_on_any_run() {
    let dir = project(
        "broken",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I call {broken\n    Given Show all variables\n",
            ),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("a.feature:2"), "{text}");
}

#[test]
fn a_body_is_checked_only_when_a_selected_scenario_reaches_it() {
    let template = (
        "steps/a.feature",
        "Feature: a\n  Scenario: I use a missing thing\n    Given the moon is full\n",
    );
    let unreached = project(
        "unreached",
        CONFIG,
        &[template, ("features/f.feature", SHOW)],
    );
    let (code, text) = run(&unreached);
    assert_eq!(code, Some(0), "{text}");

    let reached = project(
        "reached",
        CONFIG,
        &[
            template,
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given Show all variables\n    And I use a missing thing\n",
            ),
        ],
    );
    let (code, text) = run(&reached);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("unknown step") && text.contains("a.feature:3"),
        "{text}"
    );
}

#[test]
fn a_cycle_through_templates_is_exit_two_naming_every_hop() {
    let dir = project(
        "cycle",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do A\n    Given I do B\n  Scenario: I do B\n    Given I do A\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do A\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("cycle in templates"), "{text}");
    assert!(text.contains("a.feature:3 I do B"), "{text}");
}

#[test]
fn including_a_template_file_says_how_to_call_it_and_a_plain_file_still_works_from_one() {
    let dir = project(
        "include",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do A\n    Given I include \"../helpers/h.feature\"\n",
            ),
            (
                "helpers/h.feature",
                "Feature: h\n  Scenario: h\n    Given set variable \"h\" to \"1\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do A\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "{text}");

    let bad = project(
        "include-template",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do A\n    Given Show all variables\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I include \"../steps/a.feature\" scenario \"I do A\"\n",
            ),
        ],
    );
    let (code, text) = run(&bad);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("call it as: Given I do A"), "{text}");
    assert!(text.contains("f.feature:3"), "{text}");
}

#[test]
fn a_missing_templates_folder_is_not_an_error() {
    let dir = project(
        "missing",
        "paths: [features]\ntemplates: [steps, nowhere]\nresources:\n  api: {}\n",
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do A\n    Given Show all variables\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do A\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn list_never_shows_a_template_file_as_a_test() {
    let files = [
        (
            "steps/a.feature",
            "Feature: a\n  Scenario: I do A\n    Given Show all variables\n",
        ),
        (
            "features/f.feature",
            "Feature: f\n  Scenario: s\n    Given I do A\n",
        ),
    ];
    // `paths` holds the templates, as the config or as `--templates` has it.
    let by_config = project(
        "list-config",
        "paths: [.]\ntemplates: [steps]\nresources:\n  api: {}\n",
        &files,
    );
    let by_flag = project("list-flag", "paths: [.]\nresources:\n  api: {}\n", &files);
    for (dir, args) in [
        (by_config, vec!["list"]),
        (by_flag, vec!["list", "--templates", "steps"]),
    ] {
        let (code, text) = bddkit(&args, &dir);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("f.feature"), "{text}");
        assert!(!text.contains("a.feature"), "{text}");
    }
}

#[test]
fn a_macro_called_from_a_test_validates_the_templates_it_calls() {
    let macros = "- step: I do the macro thing\n  do: [I do the template thing]\n";
    let template = "Feature: a\n  Scenario: I do the template thing\n    Given the moon is full\n";
    let config = "paths: [features]\nmacro_paths: [macros.yaml]\ntemplates: [steps]\nresources:\n  api: {}\n";
    let reached = project(
        "macro-reached",
        config,
        &[
            ("macros.yaml", macros),
            ("steps/a.feature", template),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do the macro thing\n",
            ),
        ],
    );
    let (code, text) = run(&reached);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("a.feature:3") && text.contains("unknown step"),
        "{text}"
    );

    let unreached = project(
        "macro-unreached",
        config,
        &[
            ("macros.yaml", macros),
            ("steps/a.feature", template),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = run(&unreached);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_cycle_through_a_template_and_a_macro_is_exit_two() {
    let dir = project(
        "mixed-cycle",
        "paths: [features]\nmacro_paths: [macros.yaml]\ntemplates: [steps]\nresources:\n  api: {}\n",
        &[
            (
                "macros.yaml",
                "- step: I do the macro thing\n  do: [I do the template thing]\n",
            ),
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do the template thing\n    Given I do the macro thing\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do the template thing\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("cycle in templates and macros"), "{text}");
}

#[test]
fn the_background_of_a_rule_runs_on_every_call_after_the_files_own() {
    let dir = project(
        "rule",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Background:\n    Given set variable \"order\" to \"file\"\n  Rule: r\n    Background:\n      Given set variable \"rule\" to \"yes\"\n    @exports(order,rule)\n    Scenario: I do the ruled thing\n      Given variable \"order\" should be equal to \"file\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do the ruled thing\n    And I do the ruled thing\n    Then variable \"rule\" should be equal to \"yes\"\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_failing_template_step_names_the_template_file_and_line() {
    let dir = project(
        "fail-suffix",
        CONFIG,
        &[
            (
                "steps/auth.feature",
                "Feature: auth\n  Scenario: I am logged in\n    Given variable \"nope\" should be equal to \"1\"\n",
            ),
            (
                "features/orders.feature",
                "Feature: orders\n  Scenario: s\n    When I am logged in\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("(template steps/auth.feature:2)\n"), "{text}");
}

#[test]
fn a_nested_template_failure_lists_the_innermost_template_first() {
    let dir = project(
        "fail-nested",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do outer\n    Given I do inner\n  Scenario: I do inner\n    Given variable \"nope\" should be equal to \"1\"\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    When I do outer\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("(template steps/a.feature:4)\n(template steps/a.feature:2)\n"),
        "{text}"
    );
}

#[test]
fn a_template_call_names_the_file_of_the_selected_environment() {
    let config = "paths: [features]\ntemplates: [steps/env/${APP_ENV}/]\nresources:\n  api: {}\n";
    let step = |env: &str| {
        format!(
            "Feature: s\n  Scenario: I am logged in\n    Given set variable \"env\" to \"{env}\"\n"
        )
    };
    let dir = project(
        "env-file",
        config,
        &[
            ("steps/env/dev/session.feature", &step("dev")),
            ("steps/env/sand/session.feature", &step("sand")),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    When I am logged in\n",
            ),
        ],
    );
    let events = dir.join("events.ndjson");
    let (code, text) = bddkit(
        &[
            "run",
            "--env",
            "sand",
            "--events",
            events.to_str().expect("utf8"),
        ],
        &dir,
    );
    assert_eq!(code, Some(0), "{text}");
    let call = std::fs::read_to_string(&events)
        .expect("stream")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("json"))
        .find(|e| e["type"] == "step_started" && e["text"] == "I am logged in")
        .expect("the call");
    assert_eq!(
        call["definition"]["file"], "steps/env/sand/session.feature",
        "{call}"
    );
}

#[test]
fn a_template_reached_after_a_bad_step_is_still_called_and_its_problem_is_a_failed_row() {
    let dir = project(
        "after-bad",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I do A\n    Given the moon is full\n    And I do B\n  Scenario: I do B\n    Given the sun is out\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I do A\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["doctor"], &dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("the sun is out"), "{text}");
    assert!(!text.contains("called by no scenario"), "{text}");
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("the sun is out"), "{text}");
}

#[test]
fn doctor_warns_about_a_missing_folder_and_a_broken_template_nobody_calls() {
    let dir = project(
        "doctor",
        "paths: [features]\ntemplates: [steps, nowhere]\nresources:\n  api: {}\n",
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I use a missing thing\n    Given the moon is full\n  Scenario: I ask for \"{who}\"\n    Given Show all variables\n",
            ),
            ("features/f.feature", SHOW),
        ],
    );
    let (code, text) = bddkit(&["doctor"], &dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("the folder does not exist"), "{text}");
    assert!(
        text.contains(
            "template \"I use a missing thing\" is called by no scenario in this suite and would fail"
        ),
        "{text}"
    );
    assert!(
        text.contains("has no type and can match across quotes"),
        "{text}"
    );

    // The same body, called: a failed row, as in `run`.
    let called = project(
        "doctor-called",
        CONFIG,
        &[
            (
                "steps/a.feature",
                "Feature: a\n  Scenario: I use a missing thing\n    Given the moon is full\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given I use a missing thing\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["doctor"], &called);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("unknown step"), "{text}");
}

const REGISTER: &str = "Feature: auth\n  @exports(joined,literal)\n  Scenario: I register a buyer \"{email:text}\" with password \"{password:secret}\"\n    Given set variable \"joined\" to \"<<email>>/<<password>>\"\n    And set variable \"literal\" to \"<email>\"\n    And Show all variables\n";

#[test]
fn a_typed_secret_parameter_is_read_as_a_variable_and_never_printed() {
    let dir = project(
        "params",
        CONFIG,
        &[
            ("steps/auth.feature", REGISTER),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    When I register a buyer \"anna@x.test\" with password \"Hunter2!\"\n    Then variable \"joined\" should be equal to \"anna@x.test/Hunter2!\"\n    And variable \"literal\" should be equal to \"<email>\"\n",
            ),
        ],
    );
    let events = dir.join("events.ndjson");
    let (code, text) = bddkit(&["run", "--events", events.to_str().expect("utf8")], &dir);
    assert_eq!(code, Some(0), "{text}");
    let stream = std::fs::read_to_string(&events).expect("stream");
    assert!(
        !text.contains("Hunter2!") && !stream.contains("Hunter2!"),
        "{text}\n{stream}"
    );
    let texts: Vec<String> = stream
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("json"))
        .filter(|e| e["type"] == "step_started")
        .filter_map(|e| e["text"].as_str().map(str::to_owned))
        .collect();
    assert!(
        texts.contains(&"I register a buyer \"anna@x.test\" with password \"***\"".to_owned()),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("<<email>>/<<password>>")),
        "{texts:?}"
    );
}

#[test]
fn an_outline_row_of_the_wrong_type_for_a_template_parameter_is_exit_two() {
    let dir = project(
        "outline-type",
        CONFIG,
        &[
            (
                "steps/wait.feature",
                "Feature: w\n  Scenario: I wait {n:uint} times\n    Given Show all variables\n",
            ),
            (
                "features/f.feature",
                "Feature: f\n  Scenario Outline: s\n    When I wait <n> times\n    Examples:\n      | n   |\n      | 3   |\n      | abc |\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("abc"), "{text}");
}

#[test]
fn an_outline_template_keeps_angle_brackets_as_text_and_checks_a_slot_value() {
    let dir = project(
        "outline-template",
        CONFIG,
        &[
            (
                "steps/take.feature",
                "Feature: t\n  @exports(got)\n  Scenario Outline: I take {n:uint} and \"{who}\"\n    Given set variable \"got\" to \"<n>|<<n>>|<who>|<<who>>\"\n\n    Examples:\n      | other |\n      | x     |\n",
            ),
            (
                "features/ok.feature",
                "Feature: ok\n  Scenario: s\n    When I take 3 and \"bob\"\n    Then variable \"got\" should be equal to \"<n>|3|<who>|bob\"\n",
            ),
            (
                "features/bad.feature",
                "Feature: bad\n  Scenario: s\n    Given set variable \"v\" to \"abc\"\n    When I take <<v>> and \"bob\"\n",
            ),
        ],
    );
    let (code, text) = run(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("parameter <n> expects uint, got \"abc\""),
        "{text}"
    );
    assert!(text.contains("files: 2, scenarios: 2, failed: 1"), "{text}");
}

#[test]
fn doctor_warns_about_the_examples_rows_of_every_template_and_exits_zero() {
    let template = "Feature: a\n  Scenario Outline: reached {y:uint}\n    Given Show all variables\n\n    Examples:\n      | wrong |\n      | 1     |\n  Scenario Outline: unreached {z:uint}\n    Given Show all variables\n\n    Examples:\n      | z   |\n      | abc |\n";
    let dir = project(
        "doctor-rows",
        CONFIG,
        &[
            ("steps/a.feature", template),
            (
                "features/f.feature",
                "Feature: f\n  Scenario: s\n    Given reached 1\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["doctor"], &dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("! templates steps/a.feature:5"), "{text}");
    assert!(text.contains("no column for <y>"), "{text}");
    assert!(text.contains("steps/a.feature:13"), "{text}");
    assert!(text.contains("expects uint"), "{text}");
    let (code, text) = run(&dir);
    assert_eq!(code, Some(0), "run does not refuse this suite: {text}");
}
