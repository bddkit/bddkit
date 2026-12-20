//! ABI 6: `bddkit_scenario_end` and `bddkit_file_end`, and the `media` event.

use super::{ECHO_GROUP, assert_green, project, read_stream, run_with, stdout_of};
use serde_json::Value;
use std::path::Path;

const TWO_SCENARIOS: &str = "Feature: f
  Scenario: first
    When I echo \"x\" as \"a\"

  Scenario: second
    When I echo \"y\" as \"b\"
";

/// The echo group with a hook log beside the dir's own files.
fn logged(dir: &Path) -> String {
    format!(
        "  echo:\n    main:\n      prefix: \"p-\"\n      end_log: \"{}\"\n",
        dir.join("hooks.log").display()
    )
}

/// A run with a stream and NO `--evidence`: a hook's media must not need it.
fn stream_of(dir: &Path, hook: &str) -> Vec<Value> {
    let out = run_with(
        dir,
        &["--events", "events.ndjson", "--artifacts-dir", "evidence"],
        &[("BDDKIT_ECHO_FIXTURE_HOOK", hook)],
    );
    assert_green(&out);
    read_stream(dir)
}

fn media(stream: &[Value]) -> Vec<&Value> {
    stream.iter().filter(|e| e["type"] == "media").collect()
}

fn index_of(stream: &[Value], kind: &str, matching: impl Fn(&Value) -> bool) -> usize {
    stream
        .iter()
        .position(|e| e["type"] == kind && matching(e))
        .unwrap_or_else(|| panic!("no {kind} event in {stream:#?}"))
}

#[test]
fn a_file_end_file_is_a_media_event_before_file_finished_without_evidence() {
    let dir = project("hook-file-end", TWO_SCENARIOS, ECHO_GROUP);
    let stream = stream_of(&dir, "video");

    assert!(
        stream.iter().all(|e| e["type"] != "evidence"),
        "no evidence"
    );
    let file_media: Vec<_> = media(&stream)
        .into_iter()
        .filter(|e| e.get("scenario").is_none())
        .collect();
    assert_eq!(file_media.len(), 1, "{stream:#?}");
    let event = file_media[0];
    assert_eq!(event["file"], "features/plugin.feature");
    assert_eq!(event["group"], "echo");
    assert_eq!(event["resource"], "main");
    assert_eq!(event["kind"], "video");
    assert_eq!(event["title"], "Video");
    assert_eq!(event["media_type"], "video/mp4");
    assert_eq!(event["size"], 18);
    let path = event["path"].as_str().expect("a path");
    assert!(path.ends_with("/file_end.mp4"), "{path}");
    assert!(dir.join("evidence").join(path).is_file());
    // On the scale of `t` (ms from the run's start), not a unix time.
    assert!(
        event["started_t"].as_u64().is_some_and(|t| t < 600_000),
        "{event}"
    );

    let media_at = index_of(&stream, "media", |e| e.get("scenario").is_none());
    let finished_at = index_of(&stream, "file_finished", |_| true);
    assert!(media_at < finished_at, "media comes before file_finished");
}

#[test]
fn a_scenario_end_media_event_names_its_scenario_and_precedes_scenario_finished() {
    let dir = project("hook-scenario-end", TWO_SCENARIOS, ECHO_GROUP);
    let stream = stream_of(&dir, "video");

    let scenario_media: Vec<_> = media(&stream)
        .into_iter()
        .filter(|e| e.get("scenario").is_some())
        .collect();
    let numbers: Vec<_> = scenario_media
        .iter()
        .map(|e| e["scenario"].clone())
        .collect();
    assert_eq!(numbers, [0, 1], "one per scenario, the last one included");
    for number in 0..2 {
        let media_at = index_of(&stream, "media", |e| e["scenario"] == number);
        let finished_at = index_of(&stream, "scenario_finished", |e| e["scenario"] == number);
        assert!(media_at < finished_at, "scenario {number}: {stream:#?}");
    }
}

#[test]
fn the_hooks_run_in_order_and_a_run_without_a_stream_still_calls_them() {
    let dir = project("hook-order", TWO_SCENARIOS, "");
    std::fs::write(dir.join("cfg.yaml"), {
        let config = std::fs::read_to_string(dir.join("cfg.yaml")).unwrap();
        format!("{config}{}", logged(&dir))
    })
    .unwrap();
    assert_green(&run_with(&dir, &[], &[]));
    let log = std::fs::read_to_string(dir.join("hooks.log")).expect("the hooks ran");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        [
            "scenario_end p-",
            "scenario_end p-",
            "file_end p-",
            "drop p-"
        ]
    );
}

#[test]
fn a_scenario_that_never_used_a_plugin_calls_no_hook() {
    let dir = project(
        "hook-unused",
        "Feature: f\n  Scenario: s\n    Given I am in debug mode\n",
        "",
    );
    std::fs::write(dir.join("cfg.yaml"), {
        let config = std::fs::read_to_string(dir.join("cfg.yaml")).unwrap();
        format!("{config}{}", logged(&dir))
    })
    .unwrap();
    assert_green(&run_with(&dir, &[], &[]));
    assert!(!dir.join("hooks.log").exists());
}

#[test]
fn a_url_passes_through_unfetched_and_is_masked_by_value() {
    let dir = project("hook-url", TWO_SCENARIOS, ECHO_GROUP);
    let stream = stream_of(&dir, "url");

    let event = media(&stream)[0];
    assert!(
        event.get("path").is_none() && event.get("size").is_none(),
        "{event}"
    );
    assert_eq!(
        event["media_type"], "video/mp4",
        "from the url, query aside"
    );
    let url = event["url"].as_str().expect("a url");
    assert!(
        url.starts_with("https://media.example.test/v.mp4?token="),
        "{url}"
    );
    assert!(!url.contains("hook-url-secret"), "{url}");
    let text = std::fs::read_to_string(dir.join("events.ndjson")).unwrap();
    assert!(
        !text.contains("hook-url-secret"),
        "the secret reached the stream"
    );
}

#[test]
fn a_refusing_hook_is_a_warning_and_the_run_stays_green() {
    let dir = project("hook-refuse", TWO_SCENARIOS, ECHO_GROUP);
    let out = run_with(
        &dir,
        &["--events", "events.ndjson"],
        &[("BDDKIT_ECHO_FIXTURE_HOOK", "refuse")],
    );
    assert_green(&out);
    let stdout = stdout_of(&out);
    assert!(stdout.contains("WARN"), "{stdout}");
    assert!(stdout.contains("the echo hook refused with"), "{stdout}");
    assert!(!stdout.contains("hook-error-secret"), "{stdout}");
    assert!(
        !media(&read_stream(&dir)).is_empty(),
        "a diagnostic is read on any ok"
    );
}

#[test]
fn a_diagnostic_a_hook_may_not_return_costs_only_itself() {
    let dir = project("hook-mixed", TWO_SCENARIOS, ECHO_GROUP);
    let out = run_with(
        &dir,
        &["--events", "events.ndjson", "--artifacts-dir", "evidence"],
        &[("BDDKIT_ECHO_FIXTURE_HOOK", "mixed")],
    );
    assert_green(&out);
    let stream = read_stream(&dir);
    let kinds: Vec<_> = media(&stream).iter().map(|e| e["title"].clone()).collect();
    assert!(kinds.iter().all(|title| title == "Video"), "{kinds:?}");
    assert_eq!(kinds.len(), 3, "the video of each hook survives");
    let stdout = stdout_of(&out);
    assert!(stdout.contains("not supported"), "{stdout}");
    assert!(
        stdout.contains("must be a string, http or https"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("ftp://"),
        "a warning quotes no url: {stdout}"
    );
}

#[test]
fn a_malformed_hook_reply_is_never_quoted() {
    let dir = project("hook-malformed", TWO_SCENARIOS, ECHO_GROUP);
    let out = run_with(
        &dir,
        &["--events", "events.ndjson"],
        &[("BDDKIT_ECHO_FIXTURE_HOOK", "malformed")],
    );
    assert_green(&out);
    let stdout = stdout_of(&out);
    assert!(stdout.contains("malformed reply"), "{stdout}");
    assert!(
        !stdout.contains("hook-malformed-secret") && !stdout.contains("nope"),
        "{stdout}"
    );
    assert!(media(&read_stream(&dir)).is_empty());
}

#[test]
fn a_per_worker_file_ends_its_scenarios_then_the_file_then_drops_the_instance() {
    let dir = project("hook-per-worker", TWO_SCENARIOS, "");
    std::fs::write(dir.join("cfg.yaml"), {
        let config = std::fs::read_to_string(dir.join("cfg.yaml")).unwrap();
        format!("{config}{}", logged(&dir))
    })
    .unwrap();
    assert_green(&run_with(
        &dir,
        &[],
        &[("BDDKIT_ECHO_FIXTURE_MODE", "per_worker")],
    ));
    let log = std::fs::read_to_string(dir.join("hooks.log")).expect("the hooks ran");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        [
            "scenario_end p-",
            "scenario_end p-",
            "file_end p-",
            "drop p-"
        ]
    );
}

#[cfg(unix)]
#[test]
fn nothing_is_called_after_an_interrupt() {
    use std::io::{BufRead, Read};
    use std::process::{Command, Stdio};

    // Two instances in one scenario, and a step that outlasts the signal, so
    // the scenario and the file END while the interrupt's cleanup is still
    // running. That sweep is sequential and each drop waits 2 s: the first
    // handle is gone from the registry, the second is still registered, so
    // only the interrupt check keeps its hook from being called.
    let dir = project(
        "hook-interrupt",
        "Feature: f\n  Scenario: s\n    When I echo \"x\" as \"a\"\n    And I use \"b\" echo\n    And I echo \"y\" as \"b\"\n    And I sleep \"2\" seconds\n",
        "",
    );
    std::fs::write(dir.join("cfg.yaml"), {
        let config = std::fs::read_to_string(dir.join("cfg.yaml")).unwrap();
        let log = dir.join("hooks.log").display().to_string();
        let instance = |name: &str| {
            format!(
                "    {name}:\n      prefix: \"{name}-\"\n      end_log: \"{log}\"\n      drop_delay_ms: 2000\n"
            )
        };
        format!(
            "{config}  echo:\n{}{}default_echo: main\n",
            instance("main"),
            instance("b")
        )
    })
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(["run", "--config", "cfg.yaml"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bddkit");
    // The interrupt handler is registered before `run <id>` is printed; a
    // signal sent earlier kills the process with the OS default, so wait for
    // the line instead of a fixed delay (a loaded machine overran 400 ms).
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut seen = String::new();
    while !seen.contains("run ") {
        assert!(
            stdout.read_line(&mut seen).unwrap() > 0,
            "no run line: {seen}"
        );
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(
        child.try_wait().unwrap().is_none(),
        "ended before the signal"
    );
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    stdout.read_to_string(&mut seen).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(130), "{seen}");
    let log = std::fs::read_to_string(dir.join("hooks.log")).unwrap_or_default();
    assert!(
        !log.contains("_end"),
        "a hook ran after the interrupt: {log}"
    );
}
