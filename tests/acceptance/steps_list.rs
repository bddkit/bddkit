//! `bddkit steps list` shows the templates and macros of a suite with
//! `file:line`, under the environment `--env` names (#371).

use super::templates::project;
use serde_json::Value;
use std::path::Path;
use std::process::Command;

const CONFIG: &str = "paths: [features]\ntemplates: [steps/common/, steps/env/${APP_ENV}/]\nmacro_paths: [macros]\nresources: {}\n";

const AUTH: &str = "Feature: Auth\n  @requires(env:SHOP_TOKEN)\n  @exports(buyer_id)\n  @docstring(body)\n  Scenario: I register a buyer \"{email:text}\" aged {age:uint}\n    Registers the buyer.\n    A second line that -v does not show.\n    Given set variable \"buyer_id\" to \"b-1\"\n";
const DEV: &str =
    "Feature: dev\n  Scenario: I open the environment\n    Given Show all variables\n";
const SAND: &str =
    "Feature: sand\n  Scenario: I open the environment\n    Given Show all variables\n";
const MACROS: &str =
    "- step: I wait for {what}\n  exports: [done]\n  do:\n    - I sleep 0 seconds\n";

fn suite(name: &str) -> std::path::PathBuf {
    project(
        name,
        CONFIG,
        &[
            ("steps/common/auth.feature", AUTH),
            ("steps/env/dev/open.feature", DEV),
            ("steps/env/sand/open.feature", SAND),
            ("macros/m.yaml", MACROS),
        ],
    )
}

fn list(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(["steps", "list"])
        .args(args)
        .args(["--config", "cfg.yaml"])
        .current_dir(dir)
        .env_remove("APP_ENV")
        .env_remove("BDDKIT_TEMPLATES")
        .env_remove("BDDKIT_MACRO_PATHS")
        .output()
        .expect("run bddkit");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

fn rows(dir: &Path, args: &[&str]) -> Vec<Value> {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let (code, text) = list(dir, &all);
    assert_eq!(code, Some(0), "{text}");
    serde_json::from_str(&text).expect("a JSON array")
}

fn row<'a>(rows: &'a [Value], template: &str) -> &'a Value {
    rows.iter()
        .find(|r| r["template"] == template)
        .unwrap_or_else(|| panic!("no row {template:?} in {rows:?}"))
}

#[test]
fn a_template_row_carries_its_site_parameters_exports_and_requirements() {
    let dir = suite("row");
    let all = rows(&dir, &[]);
    let t = row(&all, "I register a buyer \"<email>\" aged <age>");
    assert_eq!(t["group"], "templates");
    assert_eq!(t["source"], "template");
    assert_eq!(t["kind"], "call");
    assert_eq!(t["file"], "steps/common/auth.feature");
    assert_eq!(t["line"], 5);
    assert_eq!(
        t["params"],
        serde_json::json!([{"name": "email", "type": "text"}, {"name": "age", "type": "uint"}])
    );
    assert_eq!(t["exports"], serde_json::json!(["buyer_id"]));
    assert_eq!(t["requires"], serde_json::json!(["env:SHOP_TOKEN"]));
    assert_eq!(t["docstring"], "body");
    assert_eq!(t["description"], "Registers the buyer.");
}

#[test]
fn a_macro_row_and_a_builtin_row_say_where_they_come_from() {
    let dir = suite("macro");
    let all = rows(&dir, &[]);
    let m = row(&all, "I wait for <what>");
    assert_eq!(m["group"], "macros");
    assert_eq!(m["source"], "macro");
    assert_eq!(m["kind"], "call");
    assert_eq!(m["file"], "macros/m.yaml");
    assert_eq!(m["line"], 1);
    assert_eq!(m["exports"], serde_json::json!(["done"]));

    let builtin = row(&all, "I sleep <seconds> seconds");
    assert_eq!(builtin["source"], "builtin");
    assert!(builtin.get("file").is_none(), "{builtin}");
}

#[test]
fn env_picks_the_implementation_of_the_environment() {
    let dir = suite("env");
    let site = |args: &[&str]| {
        let all = rows(&dir, args);
        let hits: Vec<_> = all
            .iter()
            .filter(|r| r["template"] == "I open the environment")
            .map(|r| r["file"].as_str().expect("file").to_string())
            .collect();
        assert_eq!(hits.len(), 1, "{all:?}");
        hits[0].clone()
    };
    assert_eq!(site(&[]), "steps/env/dev/open.feature");
    assert_eq!(site(&["--env", "sand"]), "steps/env/sand/open.feature");
}

#[test]
fn the_text_form_names_file_and_line_and_v_shows_the_first_description_line() {
    let dir = suite("text");
    let (code, text) = list(&dir, &["templates", "-v"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("I register a buyer \"<email>\" aged <age>  steps/common/auth.feature:5"),
        "{text}"
    );
    assert!(text.contains("    Registers the buyer."), "{text}");
    assert!(!text.contains("second line"), "{text}");
    assert!(!text.contains("I sleep"), "narrowed to templates:\n{text}");
}

#[test]
fn the_templates_flag_replaces_the_configs_list() {
    let dir = suite("flag");
    let all = rows(&dir, &["--templates", "steps/env/sand"]);
    assert_eq!(
        row(&all, "I open the environment")["file"],
        "steps/env/sand/open.feature"
    );
    assert!(!all.iter().any(|r| {
        r["template"]
            .as_str()
            .is_some_and(|t| t.starts_with("I register"))
    }));
}

#[test]
fn a_template_file_that_does_not_load_is_exit_two() {
    let dir = suite("broken");
    std::fs::write(dir.join("steps/common/bad.feature"), "not gherkin at all\n").expect("write");
    let (code, text) = list(&dir, &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("bad.feature"), "{text}");
}
