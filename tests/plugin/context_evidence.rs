//! A failure context diagnostic marked `evidence` is an `evidence` event of the
//! failed step.

use super::failure_context::TWO_ECHOES;
use super::{ECHO_GROUP, macro_project, project, read_stream, run_with, stdout_of};
use serde_json::Value;
use std::path::Path;

const CORE_FAILS: &str = "    Then variable \"seen\" should be equal to \"never\"\n";

fn core_failure() -> String {
    format!("Feature: f\n  Scenario: s\n    When I echo \"x\" as \"seen\"\n{CORE_FAILS}")
}

fn flagged_run(dir: &Path, args: &[&str]) -> (String, Vec<Value>) {
    let mut all = vec!["--events", "events.ndjson"];
    all.extend_from_slice(args);
    let out = run_with(dir, &all, &[("BDDKIT_ECHO_FIXTURE_CONTEXT", "flagged")]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout_of(&out));
    (stdout_of(&out), read_stream(dir))
}

fn of_context(stream: &[Value]) -> Vec<&Value> {
    stream
        .iter()
        .filter(|e| e["type"] == "evidence" && e["title"] == "flagged")
        .collect()
}

#[test]
fn a_flagged_context_diagnostic_is_evidence_of_the_failed_step() {
    let dir = project("context-flagged", &core_failure(), ECHO_GROUP);
    let (text, stream) = flagged_run(&dir, &["--evidence"]);

    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 1, "{stream:?}");
    let event = evidence[0];
    assert_eq!(event["step"], 1);
    assert_eq!(
        (event["group"].as_str(), event["resource"].as_str()),
        (Some("echo"), Some("main"))
    );
    assert_eq!(event["content"], "p- holds *** and ctx-secret-o-");
    assert!(event.get("attempt").is_none(), "{event}");
    assert!(event.get("deferred").is_none(), "{event}");
    assert!(
        !stream.iter().any(|e| e["title"] == "unflagged"),
        "{stream:?}"
    );
    // The dump keeps every diagnostic, flagged or not.
    assert!(text.contains("console only"), "{text}");
    assert!(text.contains("its path is relative"), "{text}");
}

#[test]
fn a_deferred_step_holds_its_context_evidence() {
    let dir = project("context-deferred", &core_failure(), ECHO_GROUP);
    let (_, stream) = flagged_run(&dir, &["--evidence=failures"]);

    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 1, "{stream:?}");
    assert_eq!(evidence[0]["deferred"], true);
}

#[test]
fn a_step_without_evidence_gets_none_from_its_context() {
    for args in [&[][..], &["--evidence=marked"][..]] {
        let dir = project("context-off", &core_failure(), ECHO_GROUP);
        let (text, stream) = flagged_run(&dir, args);
        assert!(!text.contains("its path is relative"), "{args:?}: {text}");
        assert!(of_context(&stream).is_empty(), "{args:?}: {stream:?}");
    }
}

#[test]
fn context_evidence_belongs_to_the_innermost_step() {
    let dir = macro_project(
        "context-inner",
        "Feature: f\n  Scenario: s\n    When I check the echo twice\n    And I echo \"z\" as \"never_run\"\n",
        "- step: 'I check the echo twice'\n  do:\n    - I echo \"x\" as \"seen\"\n    - variable \"seen\" should be equal to \"never\"\n",
    );
    let (_, stream) = flagged_run(&dir, &["--evidence"]);

    let failed = stream
        .iter()
        .find(|e| e["type"] == "step_finished" && e["status"] == "failed")
        .expect("a failed step");
    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 1, "{stream:?}");
    assert_eq!(evidence[0]["step"], failed["step"]);
}

#[test]
fn only_the_failing_handle_s_context_carries_the_attempt_number() {
    const ARMED: &str = "    When I expect the next assertion to pass within \"1\" seconds, checking every \"20\" milliseconds\n";
    let own = format!(
        "Feature: f\n  Scenario: s\n{ARMED}    Then the echo answers by attempt:\n      \"\"\"\n      [{{\"status\":\"not_yet\",\"error\":\"no\"}}]\n      \"\"\"\n"
    );
    let dir = project("context-attempt-own", &own, ECHO_GROUP);
    let (_, stream) = flagged_run(&dir, &["--evidence"]);
    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 1, "{stream:?}");
    let attempts = &stream
        .iter()
        .find(|e| e["type"] == "step_finished" && e["step"] == 1)
        .expect("finished")["attempts"];
    assert_eq!(&evidence[0]["attempt"], attempts);

    let other = format!(
        "Feature: f\n  Scenario: s\n    When I echo \"x\" as \"seen\"\n{ARMED}{CORE_FAILS}"
    );
    let dir = project("context-attempt-other", &other, ECHO_GROUP);
    let (_, stream) = flagged_run(&dir, &["--evidence"]);
    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 1, "{stream:?}");
    assert!(evidence[0].get("attempt").is_none(), "{stream:?}");
}

#[test]
fn a_context_file_is_referenced_by_its_evidence() {
    let dir = project("context-file", &core_failure(), ECHO_GROUP);
    let (_, stream) = flagged_run(&dir, &["--evidence"]);

    let event = stream
        .iter()
        .find(|e| e["type"] == "evidence" && e["title"] == "file")
        .expect("the file diagnostic");
    assert_eq!(event["size"], 3);
    assert_eq!(event["media_type"], "image/png");
    assert!(
        event["path"]
            .as_str()
            .is_some_and(|p| std::path::Path::new(p)
                .extension()
                .is_some_and(|x| x == "png")),
        "{event}"
    );
}

#[test]
fn a_secret_one_context_declares_is_masked_in_another_s_event() {
    let dir = project(
        "context-cross-secret",
        &format!(
            "Feature: f\n  Scenario: s\n    When I echo \"x\" as \"seen\"\n    And I use \"other\" echo\n    And I echo \"y\" as \"seen\"\n{CORE_FAILS}"
        ),
        TWO_ECHOES,
    );
    let (_, stream) = flagged_run(&dir, &["--evidence"]);

    let evidence = of_context(&stream);
    assert_eq!(evidence.len(), 2, "{stream:?}");
    for event in evidence {
        assert!(!event.to_string().contains("ctx-secret"), "{event}");
    }
}
