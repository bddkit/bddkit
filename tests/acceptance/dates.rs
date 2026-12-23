//! The date functions (#418): one reading per scenario for every scope a step
//! reaches, one per run, and a wrong argument refused before the run.

use super::templates::{bddkit, project};
use serde_json::Value;

const CONFIG: &str =
    "paths: [features]\ntemplates: [steps]\nmacro_paths: [macros.yaml]\nresources:\n  api: {}\n";

const MACROS: &str = "- step: the macro sees {t}\n  do:\n    - 'variable \"t\" should be equal to \"<<now(unix_ms)>>\"'\n";

const INCLUDED: &str = "Feature: i
  Scenario Outline: included
    Given set variable \"column\" to \"<t>\"
    Then variable \"t\" should be equal to \"<<now(unix_ms)>>\"

    Examples:
      | t |
      | x |
";

#[test]
fn a_scenario_has_one_now_in_every_scope_and_a_run_one_run_now() {
    let feature = "Feature: f
  Scenario: first
    Given set variable \"first\" to \"<<now(unix_ms)>>\"
    And set variable \"run\" to \"<<run_now(unix_ms)>>\"
    And I sleep 1 seconds
    Then variable \"first\" should be equal to \"<<now(unix_ms)>>\"
    And variable \"first\" should not be equal to \"<<live_now(unix_ms)>>\"
    And the time is unchanged
    And the macro sees <<first>>
    And I include \"../inc/i.feature\"
      | t         |
      | <<first>> |

  Scenario: second
    Given I sleep 1 seconds
    Then variable \"first\" should not be equal to \"<<now(unix_ms)>>\"
";
    let template = "Feature: t
  @imports(first)
  Scenario: the time is unchanged
    Given I sleep 1 seconds
    Then variable \"first\" should be equal to \"<<now(unix_ms)>>\"
";
    let other = "Feature: g
  Scenario: s
    Given I sleep 1 seconds
    And set variable \"run\" to \"<<run_now(unix_ms)>>\"
";
    let dir = project(
        "dates-scopes",
        CONFIG,
        &[
            ("features/a.feature", feature),
            ("features/b.feature", other),
            ("steps/t.feature", template),
            ("macros.yaml", MACROS),
            ("inc/i.feature", INCLUDED),
        ],
    );
    let (code, text) = bddkit(&["run", "--events", "ev.ndjson", "--evidence"], &dir);
    assert_eq!(code, Some(0), "{text}");

    let events: Vec<Value> = std::fs::read_to_string(dir.join("ev.ndjson"))
        .expect("events")
        .lines()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    let started = events[0]["started_at_unix_ms"].to_string();
    let run_now: Vec<&Value> = events
        .iter()
        .flat_map(|event| event["vars"].as_array().into_iter().flatten())
        .filter(|slot| slot[0] == "run_now(unix_ms)")
        .collect();
    assert_eq!(run_now.len(), 2);
    for slot in run_now {
        assert_eq!(slot[1], started.as_str());
    }

    // Without a stream there is no `run_started`, and the value still exists.
    let (code, text) = bddkit(&["run"], &dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_wrong_argument_is_exit_2_wherever_the_slot_is_written() {
    let step = "Feature: f\n  Scenario: s\n    Given set variable \"a\" to \"<<now(banana)>>\"\n";
    let calls = |call: &str| format!("Feature: f\n  Scenario: s\n    Given {call}\n");
    let table = calls("Print table:\n      | <<today(+2h)>> |");
    let docstring = calls(
        "variable \"a\" should contain JSON:\n      \"\"\"\n      \"<<now(+3:00)>>\"\n      \"\"\"",
    );
    let with = calls(
        "I include \"../inc/ok.feature\"\n      | t              |\n      | <<now(banana)>> |",
    );
    let included = calls("I include \"../inc/bad.feature\"");
    let templated = calls("I am broken");
    let macroed = calls("the broken macro");
    let bad_template = "Feature: t\n  Scenario: I am broken\n    Given set variable \"a\" to \"<<now(banana)>>\"\n";
    let bad_row = "Feature: t\n  Scenario Outline: I take \"{v}\"\n    Given Show all variables\n\n    Examples:\n      | v               |\n      | <<now(banana)>> |\n";
    let bad_macro =
        "- step: the broken macro\n  do:\n    - 'set variable \"a\" to \"<<now(banana)>>\"'\n";
    for (name, feature) in [
        ("step", step),
        ("table", table.as_str()),
        ("docstring", docstring.as_str()),
        ("with", with.as_str()),
        ("include", included.as_str()),
        ("template", templated.as_str()),
        ("macro", macroed.as_str()),
    ] {
        let macros = if name == "macro" { bad_macro } else { "[]" };
        let dir = project(
            &format!("dates-wrong-{name}"),
            CONFIG,
            &[
                ("features/a.feature", feature),
                ("steps/t.feature", bad_template),
                ("macros.yaml", macros),
                (
                    "inc/ok.feature",
                    "Feature: i\n  Scenario: s\n    Given Show all variables\n",
                ),
                ("inc/bad.feature", step),
            ],
        );
        let (code, text) = bddkit(&["run"], &dir);
        assert_eq!(code, Some(2), "{name}: {text}");
        assert!(
            text.contains("now(") || text.contains("today("),
            "{name}: {text}"
        );
    }
    let dir = project(
        "dates-wrong-row",
        CONFIG,
        &[
            ("steps/row.feature", bad_row),
            ("features/a.feature", step.replace("banana", "").as_str()),
            ("macros.yaml", "[]"),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/row.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("now(banana)"), "{text}");
}

#[test]
fn a_cell_of_a_template_run_on_its_own_can_be_a_date() {
    let rows = "Feature: t
  Scenario Outline: I take \"{v:text}\"
    Given variable \"v\" should match \"^\\d{4}-\\d\\d-\\d\\d$\"

    Examples:
      | v               |
      | <<today(+14d)>> |
";
    let dir = project(
        "dates-row",
        CONFIG,
        &[("steps/row.feature", rows), ("macros.yaml", "[]")],
    );
    let (code, text) = bddkit(&["run", "steps/row.feature"], &dir);
    assert_eq!(code, Some(0), "{text}");
}
