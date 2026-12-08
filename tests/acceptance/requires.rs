//! `@requires(env:…)` / `@requires(cmd:…)`: an unmet requirement skips the row
//! and says why in every output (#334).

use super::common::{combined, isolate_telemetry};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A scratch project: the config and one feature file.
fn project(name: &str, feature: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bddkit-requires-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("features")).expect("mkdir");
    std::fs::create_dir_all(dir.join(".bddkit")).expect("mkdir .bddkit");
    std::fs::write(
        dir.join("bddkit.yaml"),
        "paths: [features]\nresources: {}\n",
    )
    .expect("config");
    std::fs::write(dir.join("features/a.feature"), feature).expect("feature");
    dir
}

fn run(dir: &Path, env: &[(&str, &str)]) -> Output {
    run_with(dir, &[], env)
}

fn run_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut all = vec!["run", "--bddkit-dir", ".bddkit"];
    all.extend(["--junit", "junit.xml", "--cucumber-json", "cucumber.json"]);
    all.extend(["--events", "run.ndjson"]);
    all.extend_from_slice(args);
    bddkit(dir, &all, env)
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).expect("the output was written")
}

fn events(dir: &Path) -> Vec<Value> {
    read(dir, "run.ndjson")
        .lines()
        .map(|line| serde_json::from_str(line).expect("one object per line"))
        .collect()
}

fn of_type<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["type"] == kind).collect()
}

const TAGGED_FILE: &str = "@requires(env:B2B_CLIENT_ID)\nFeature: b2b\n  \
    Background:\n    Given set variable \"a\" to \"1\"\n  \
    Scenario: first\n    Then variable \"a\" should be equal to \"1\"\n  \
    Scenario: second\n    Then variable \"a\" should be equal to \"2\"\n";

const REASON: &str = "requires env B2B_CLIENT_ID (not set)";

/// The fixture run with the variable set but empty, which counts as unset.
fn run_unmet(name: &str) -> (PathBuf, Output) {
    let dir = project(name, TAGGED_FILE);
    let out = run(&dir, &[("B2B_CLIENT_ID", "")]);
    assert_eq!(out.status.code(), Some(0), "{}", combined(&out));
    (dir, out)
}

#[test]
fn a_file_with_every_row_skipped_is_one_console_line() {
    let text = combined(&run_unmet("console").1);
    assert_eq!(text.matches("SKIP").count(), 1, "{text}");
    assert!(
        text.contains(&format!("SKIP features/a.feature: {REASON}")),
        "{text}"
    );
    assert!(
        text.contains("scenarios: 0, failed: 0, skipped: 2"),
        "{text}"
    );
}

#[test]
fn junit_and_cucumber_json_carry_the_reason_of_a_skip() {
    let dir = run_unmet("reports").0;
    let junit = read(&dir, "junit.xml");
    assert!(
        junit.contains("tests=\"2\" failures=\"0\" skipped=\"2\""),
        "{junit}"
    );
    assert!(
        junit.contains(&format!("<skipped message=\"{REASON}\"/>")),
        "{junit}"
    );

    let cucumber: Value = serde_json::from_str(&read(&dir, "cucumber.json")).expect("json");
    let element = &cucumber[0]["elements"][0];
    assert_eq!(
        element["steps"].as_array().map(Vec::len),
        Some(2),
        "{element}"
    );
    assert_eq!(
        element["steps"][0]["result"]["status"], "skipped",
        "{element}"
    );
    assert_eq!(
        element["before"][0]["result"]["error_message"], REASON,
        "{element}"
    );
}

#[test]
fn the_stream_reports_a_skipped_row_and_starts_nothing() {
    let events = events(&run_unmet("stream").0);
    assert!(of_type(&events, "scenario_started").is_empty());
    assert!(of_type(&events, "step_started").is_empty());
    let skipped = of_type(&events, "scenario_skipped");
    assert_eq!(skipped.len(), 2);
    assert_eq!(skipped[0]["file"], "features/a.feature");
    assert_eq!(skipped[0]["name"], "first");
    assert_eq!(skipped[0]["reason"], REASON);
    assert_eq!(skipped[0]["tags"][0], "@requires(env:B2B_CLIENT_ID)");
    let finished = of_type(&events, "run_finished")[0];
    assert_eq!(finished["scenarios"], 0);
    assert_eq!(finished["skipped"], 2);
}

/// Two scenarios that share a requirement name it once.
#[test]
fn the_whole_file_line_names_each_requirement_once() {
    let dir = project(
        "shared",
        "Feature: shared\n  @requires(env:ZZ_A) @requires(env:ZZ_B)\n  Scenario: both\n    \
         Given set variable \"a\" to \"1\"\n  @requires(env:ZZ_A)\n  Scenario: one\n    \
         Given set variable \"a\" to \"1\"\n",
    );
    let text = combined(&run(&dir, &[]));
    let line =
        "SKIP features/a.feature: requires env ZZ_A (not set); requires env ZZ_B (not set)\n";
    assert!(text.contains(line), "{text}");
}

#[test]
fn a_program_on_path_meets_a_cmd_requirement() {
    let dir = project(
        "cmd",
        "@requires(cmd:bddkit)\nFeature: cmd\n  Scenario: one\n    \
         Given set variable \"a\" to \"1\"\n",
    );
    let binary = Path::new(env!("CARGO_BIN_EXE_bddkit"));
    let path = std::env::join_paths(binary.parent()).expect("PATH");
    let out = run(&dir, &[("PATH", path.to_str().expect("utf-8"))]);
    assert!(
        combined(&out).contains("scenarios: 1, failed: 0"),
        "{}",
        combined(&out)
    );
}

#[test]
fn a_met_requirement_runs_the_file() {
    let dir = project("met", TAGGED_FILE);
    let out = run(&dir, &[("B2B_CLIENT_ID", "x")]);
    let text = combined(&out);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the second scenario fails: {text}"
    );
    assert!(!text.contains("SKIP"), "{text}");
    assert!(text.contains("scenarios: 2, failed: 1"), "{text}");
}

#[test]
fn a_dotenv_layer_meets_a_requirement() {
    let dir = project(
        "dotenv",
        "@requires(env:B2B_CLIENT_ID) @requires(env:BDDKIT_CONFIG_DIR)\nFeature: b2b\n  \
         Scenario: one\n    Given set variable \"a\" to \"1\"\n",
    );
    std::fs::write(dir.join(".env"), "B2B_CLIENT_ID=from-file\n").expect(".env");
    let out = run(&dir, &[]);
    assert!(
        combined(&out).contains("scenarios: 1, failed: 0"),
        "{}",
        combined(&out)
    );
}

/// A skipped row before a run one: the run row keeps ordinal 0, so a consumer
/// that indexes the started scenarios is not shifted.
#[test]
fn rows_are_skipped_one_by_one_and_started_ordinals_stay_dense() {
    let dir = project(
        "rows",
        "Feature: mixed\n  \
         @requires(cmd:bddkit-no-such-program) @requires(env:B2B_CLIENT_ID)\n  \
         Scenario: needs both\n    Given set variable \"a\" to \"1\"\n  \
         Scenario Outline: row <n>\n    Given set variable \"a\" to \"<n>\"\n    \
         Examples:\n      | n |\n      | 1 |\n    \
         @requires(env:B2B_CLIENT_ID)\n    Examples:\n      | n |\n      | 2 |\n  \
         @requires(env:ZZ_RULE)\n  Rule: tagged\n    Scenario: in a rule\n      \
         Given set variable \"a\" to \"1\"\n",
    );
    let out = run(&dir, &[]);
    let text = combined(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    let both = "SKIP features/a.feature:3 › needs both: requires env B2B_CLIENT_ID (not set); \
                requires cmd bddkit-no-such-program (not found)";
    assert!(text.contains(both), "{text}");
    assert!(
        text.contains("SKIP features/a.feature:5 › row <n> [2]: requires env"),
        "{text}"
    );
    assert!(
        text.contains("scenarios: 1, failed: 0, skipped: 3"),
        "{text}"
    );
    let rule = "in a rule: requires env ZZ_RULE (not set)";
    assert!(text.contains(rule), "{text}");

    let events = events(&dir);
    assert_eq!(of_type(&events, "scenario_started")[0]["scenario"], 0);
    let ordinals: Vec<_> = of_type(&events, "scenario_skipped")
        .iter()
        .map(|e| e["scenario"].clone())
        .collect();
    assert_eq!(ordinals, [1, 2, 3]);
    assert_eq!(of_type(&events, "file_finished")[0]["skipped"], 3);
}

#[test]
fn a_malformed_requires_tag_is_exit_2() {
    for tag in [
        "requires(env:)",
        "requires()",
        "requires(os:linux)",
        "requires(HOME)",
        "requires(cmd:/bin/sh)",
    ] {
        // On an `Examples` block, which the other scheduling tags never read.
        let dir = project(
            "bad",
            &format!(
                "Feature: bad\n  Scenario Outline: o\n    Given set variable \"a\" to \"<n>\"\n    \
                 @{tag}\n    Examples:\n      | n |\n      | 1 |\n"
            ),
        );
        let out = run(&dir, &[]);
        let text = combined(&out);
        assert_eq!(out.status.code(), Some(2), "@{tag}: {text}");
        assert!(text.contains(&format!("@{tag}")), "{text}");
        assert_doctor_refuses(&dir, tag);
    }
}

fn assert_doctor_refuses(dir: &Path, tag: &str) {
    let mut doctor = Command::new(env!("CARGO_BIN_EXE_bddkit"));
    let out = isolate_telemetry(&mut doctor)
        .current_dir(dir)
        .args(["doctor", "--bddkit-dir", ".bddkit"])
        .output()
        .expect("doctor");
    let text = combined(&out);
    assert_eq!(out.status.code(), Some(1), "@{tag}: {text}");
    let named = text.contains("scheduling") && text.contains(&format!("@{tag}"));
    assert!(named, "{text}");
}

/// One scenario needs two things nothing meets, a second shares one of them, a
/// third needs nothing.
const PARTLY_UNMET: &str = "Feature: gate\n  \
    @requires(env:B2B_CLIENT_ID) @requires(cmd:bddkit-no-such-program)\n  \
    Scenario: both\n    Given set variable \"a\" to \"1\"\n  \
    @requires(env:B2B_CLIENT_ID)\n  Scenario: one\n    Given set variable \"a\" to \"1\"\n  \
    @free\n  Scenario: free\n    Given set variable \"a\" to \"1\"\n";

fn assert_refused(dir: &Path, out: &Output) {
    let text = combined(out);
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert_eq!(
        text.matches(&format!("SKIP {REASON}\n")).count(),
        1,
        "one line per requirement: {text}"
    );
    assert!(
        text.contains("SKIP requires cmd bddkit-no-such-program (not found)\n"),
        "{text}"
    );
    assert!(!text.contains("scenarios:"), "nothing ran: {text}");
    assert_eq!(read(dir, "run.ndjson"), "", "the stream stays empty");
}

#[test]
fn fail_on_skip_exits_2_before_the_run_from_flag_environment_and_config() {
    let dir = project("gate", PARTLY_UNMET);
    assert_refused(&dir, &run_with(&dir, &["--fail-on-skip"], &[]));
    assert_refused(&dir, &run(&dir, &[("BDDKIT_FAIL_ON_SKIP", "1")]));
    std::fs::write(
        dir.join("bddkit.yaml"),
        "paths: [features]\nresources: {}\nfail_on_skip: true\n",
    )
    .expect("config");
    assert_refused(&dir, &run(&dir, &[]));

    let off = run_with(
        &dir,
        &["--fail-on-skip=false"],
        &[("BDDKIT_FAIL_ON_SKIP", "1")],
    );
    assert_eq!(off.status.code(), Some(0), "{}", combined(&off));
    let off = run(&dir, &[("BDDKIT_FAIL_ON_SKIP", "false")]);
    assert_eq!(off.status.code(), Some(0), "{}", combined(&off));
}

#[test]
fn fail_on_skip_lets_a_run_with_nothing_to_skip_start() {
    let dir = project("gate-met", PARTLY_UNMET);
    let out = run_with(&dir, &["--fail-on-skip", "--tag", "free"], &[]);
    let text = combined(&out);
    assert_eq!(out.status.code(), Some(0), "unselected rows: {text}");
    assert!(text.contains("scenarios: 1, failed: 0"), "{text}");
    let out = run_with(&dir, &["--fail-on-skip", "features/a.feature:9"], &[]);
    let text = combined(&out);
    assert_eq!(out.status.code(), Some(0), "unselected lines: {text}");
    assert!(text.contains("scenarios: 1, failed: 0"), "{text}");
}

fn bddkit(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bddkit"));
    isolate_telemetry(&mut command)
        .current_dir(dir)
        .env_remove("B2B_CLIENT_ID")
        .env_remove("BDDKIT_FAIL_ON_SKIP")
        .args(args)
        .envs(env.iter().copied());
    command.output().expect("run bddkit")
}

/// `a.feature` runs one row of three; nothing of `b.feature` runs.
fn two_files(name: &str) -> PathBuf {
    let dir = project(
        name,
        "Feature: mixed\n  \
         @requires(env:B2B_CLIENT_ID)\n  Scenario: needs it\n    \
         Given set variable \"a\" to \"1\"\n  \
         Scenario Outline: row <n>\n    Given set variable \"a\" to \"<n>\"\n    \
         Examples:\n      | n |\n      | 1 |\n    \
         @slow @requires(env:B2B_CLIENT_ID)\n    Examples:\n      | n |\n      | 2 |\n",
    );
    std::fs::write(dir.join("features/b.feature"), TAGGED_FILE).expect("feature");
    dir
}

#[test]
fn list_marks_what_would_be_skipped() {
    let dir = two_files("list");
    let out = bddkit(&dir, &["list"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", combined(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "features/a.feature:3  needs it  (skip: {REASON})\n\
             features/a.feature:9  row <n> [1]\n\
             features/a.feature:13  row <n> [2]  (skip: {REASON})\n\
             features/b.feature  (skip: {REASON})\n"
        )
    );

    let out = bddkit(&dir, &["list", "--json"], &[]);
    let json: Value = serde_json::from_slice(&out.stdout).expect("json");
    let (a, b) = (&json["files"][0], &json["files"][1]);
    assert_eq!(a["skip"], Value::Null);
    assert_eq!(a["scenarios"][0]["skip"], REASON);
    assert_eq!(a["scenarios"][1]["skip"], Value::Null);
    assert_eq!(a["scenarios"][2]["skip"], REASON);
    assert_eq!(b["skip"], REASON);
    assert_eq!(b["scenarios"][1]["skip"], REASON);

    // A typed `:LINE` keeps its line: the bare path would run the whole file.
    let out = bddkit(&dir, &["list", "features/b.feature:5"], &[]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("features/b.feature:5  first  (skip: {REASON})\n")
    );

    let out = bddkit(&dir, &["list-all", "bddkit.yaml"], &[]);
    let all = combined(&out);
    assert!(
        all.contains(&format!("b.feature  (skip: {REASON})")),
        "{all}"
    );

    let met = bddkit(&dir, &["list", "--json"], &[("B2B_CLIENT_ID", "x")]);
    assert!(!combined(&met).contains("\"skip\""), "{}", combined(&met));
}

#[test]
fn doctor_names_each_unmet_requirement_and_its_files() {
    let dir = two_files("doctor");
    let doctor = |args: &[&str], env: &[(&str, &str)]| {
        let mut all = vec!["doctor", "--bddkit-dir", ".bddkit"];
        all.extend_from_slice(args);
        let out = bddkit(&dir, &all, env);
        (out.status.code(), combined(&out))
    };
    let row = "requires env B2B_CLIENT_ID\n      not set\n      \
               features/a.feature\n      features/b.feature\n";
    let (code, text) = doctor(&[], &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(&format!("! {row}")), "{text}");

    let (code, text) = doctor(&["--fail-on-skip"], &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains(&format!("✗ {row}")), "{text}");
    let (code, _) = doctor(&[], &[("BDDKIT_FAIL_ON_SKIP", "1")]);
    assert_eq!(code, Some(1));

    let (code, text) = doctor(&["--fail-on-skip"], &[("B2B_CLIENT_ID", "x")]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("requires env"), "{text}");

    std::fs::write(
        dir.join("bddkit.yaml"),
        "paths: [features]\nresources: {}\nfail_on_skip: true\n",
    )
    .expect("config");
    std::fs::write(
        dir.join("features/b.feature"),
        "@requires(cmd:bddkit-no-such-program)\nFeature: c\n  Scenario: one\n    \
         Given set variable \"a\" to \"1\"\n",
    )
    .expect("feature");
    let (code, text) = doctor(&[], &[]);
    assert_eq!(code, Some(1), "{text}");
    let cmd = "✗ requires cmd bddkit-no-such-program\n      not found\n      features/b.feature\n";
    assert!(text.contains(cmd), "{text}");

    // The config's `tags` leave every tagged row out, as they would in a run.
    std::fs::write(
        dir.join("bddkit.yaml"),
        "paths: [features/a.feature]\nresources: {}\nfail_on_skip: true\ntags: [other]\n",
    )
    .expect("config");
    std::fs::write(
        dir.join("features/a.feature"),
        "Feature: f\n  @other\n  Scenario: runs\n    Given set variable \"a\" to \"1\"\n  \
         @requires(env:B2B_CLIENT_ID)\n  Scenario: left out\n    \
         Given set variable \"a\" to \"1\"\n",
    )
    .expect("feature");
    let (code, text) = doctor(&[], &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("requires env"), "{text}");
}
