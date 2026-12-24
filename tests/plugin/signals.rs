use super::worker_project;
#[cfg(unix)]
use super::{project, read_stream};
#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs one file that holds its plugin instance for 5 seconds, sends it
/// `signals` in order (the first once the hold has begun, each later one once
/// the cleanup has) and returns the exit code, stderr and the number of drop
/// records the worker fixture wrote. The file is deliberately never allowed to
/// reach its own end, so the only thing that can have written a drop record is
/// the interrupt handler's cleanup sweep.
#[cfg(unix)]
fn interrupted_run(
    name: &str,
    signals: &[&str],
    drop_delay_ms: u64,
) -> (Option<i32>, String, usize) {
    let dir = worker_project(
        name,
        &[(
            "a.feature",
            "Feature: a\n  Scenario: s\n    When I count in the worker as \"n\"\n    And I sleep \"5\" seconds\n",
        )],
        &format!(
            "  worker:\n    main:\n      drop_log: dropped\n      drop_delay_ms: {drop_delay_ms}\n"
        ),
        1,
    );
    let mut run = SignalledRun::spawn(dir);
    run.wait_for("events.ndjson", "I sleep");
    for (i, signal) in signals.iter().enumerate() {
        if i > 0 {
            run.wait_for("stderr", "cleaning up plugins");
        }
        run.signal(signal);
    }
    let (code, dir) = run.finish();
    let recorded = read(&dir, "dropped").lines().count();
    (code, read(&dir, "stderr"), recorded)
}

/// Issue #62 and #85: a stop signal mid-run must stop promptly with 128 plus
/// the signal number (not the OS's default "killed by signal" disposition)
/// and still run `Plugins::shutdown` on the way out.
#[cfg(unix)]
fn assert_interrupt_drops_instances(name: &str, signal: &str, code: i32) {
    let (exit, stderr, recorded) = interrupted_run(name, &[signal], 0);

    assert_eq!(exit, Some(code), "{stderr}");
    assert!(
        stderr.contains(&format!("interrupted by SIG{signal}")),
        "{stderr}"
    );
    assert_eq!(
        recorded, 1,
        "Plugins::shutdown must drop the in-flight instance on interrupt\n--- stderr ---\n{stderr}"
    );
}

#[test]
#[cfg(unix)]
fn sigint_stops_new_work_and_still_drops_plugin_instances() {
    assert_interrupt_drops_instances("sigint", "INT", 130);
}

#[test]
#[cfg(unix)]
fn sigterm_exits_143_and_still_drops_plugin_instances() {
    assert_interrupt_drops_instances("sigterm", "TERM", 143);
}

#[test]
#[cfg(unix)]
fn sighup_exits_129_and_still_drops_plugin_instances() {
    assert_interrupt_drops_instances("sighup", "HUP", 129);
}

/// A second signal skips the cleanup — the fixture's 10-second drop delay
/// would otherwise outlast the whole test — and the exit code stays the
/// FIRST signal's: SIGTERM ended the run, the SIGINT only hurried it.
#[test]
#[cfg(unix)]
fn a_second_signal_exits_with_the_code_of_the_first() {
    let (exit, stderr, recorded) = interrupted_run("second-signal", &["TERM", "INT"], 10_000);

    assert_eq!(exit, Some(143), "{stderr}");
    assert!(stderr.contains("second interrupt (SIGINT)"), "{stderr}");
    assert_eq!(recorded, 0, "the cleanup must not have finished\n{stderr}");
}

/// A run whose signals are timed by what the run wrote,
/// never by a sleep in the test.
#[cfg(unix)]
struct SignalledRun {
    dir: PathBuf,
    child: std::process::Child,
}

#[cfg(unix)]
impl SignalledRun {
    /// Runs the project in `dir`; stderr and the event stream are files there.
    fn spawn(dir: PathBuf) -> Self {
        let stderr = std::fs::File::create(dir.join("stderr")).expect("create stderr");
        let child = Command::new(env!("CARGO_BIN_EXE_bddkit"))
            .args(["run", "--config", "cfg.yaml", "--events", "events.ndjson"])
            .env("BDDKIT_ECHO_FIXTURE_MODE", "per_worker")
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(stderr)
            .spawn()
            .expect("spawn bddkit");
        Self { dir, child }
    }

    fn wait_for(&mut self, file: &str, text: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !read(&self.dir, file).contains(text) {
            assert!(
                self.child.try_wait().expect("poll bddkit").is_none(),
                "the run ended without {text:?} in {file}\n{}",
                read(&self.dir, "stderr")
            );
            assert!(
                std::time::Instant::now() < deadline,
                "no {text:?} in {file}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .args([&format!("-{name}"), &self.child.id().to_string()])
            .status()
            .expect("send a signal");
        assert!(status.success(), "kill -{name} itself failed");
    }

    /// The exit code and the project directory.
    fn finish(mut self) -> (Option<i32>, PathBuf) {
        let code = self.child.wait().expect("wait for bddkit").code();
        (code, self.dir)
    }

    /// `finish` for a run a SIGINT ended.
    fn finish_interrupted(self) -> PathBuf {
        let (code, dir) = self.finish();
        assert_eq!(code, Some(130), "{}", read(&dir, "stderr"));
        dir
    }
}

/// A run of the echo fixture, one instance per file. `instances` are the
/// bodies under `resources.echo`, the first of them the default; a path in
/// them is relative to the project directory.
#[cfg(unix)]
fn echo_run(name: &str, feature: &str, instances: &[(&str, &str)]) -> SignalledRun {
    let dir = project(name, feature, "");
    let mut config = std::fs::read_to_string(dir.join("cfg.yaml")).expect("read config");
    config.push_str("  echo:\n");
    for (instance, body) in instances {
        config.push_str(&format!(
            "    {instance}: {{prefix: \"{instance}-\", {body}}}\n"
        ));
    }
    config.push_str(&format!("default_echo: {}\n", instances[0].0));
    std::fs::write(dir.join("cfg.yaml"), config).expect("write config");
    SignalledRun::spawn(dir)
}

#[cfg(unix)]
fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_default()
}

/// Issue #422: the file in flight runs on while the plugins are cleaned up, so
/// a step on an instance nobody used yet must be refused. A leaked instance
/// leaves no drop record, so what proves the refusal is the step's failure.
#[test]
#[cfg(unix)]
fn a_step_after_the_interrupt_creates_no_instance() {
    let mut run = echo_run(
        "sigint-late-instance",
        "Feature: f
  Scenario: in flight at the signal
    When I echo \"x\" as \"a\"
    And I sleep \"2\" seconds

  Scenario: on an instance the file has not used
    Given I use \"late\" echo
    When I echo \"y\" as \"b\"
",
        // The cleanup outlasts the sleep, so the second scenario runs during it.
        &[
            ("main", "drop_log: dropped, drop_delay_ms: 5000"),
            ("late", "init_log: late_init"),
        ],
    );
    run.wait_for("events.ndjson", "I sleep");
    run.signal("INT");
    let dir = run.finish_interrupted();

    let stream = read_stream(&dir);
    let failure = stream
        .iter()
        .find(|e| e["type"] == "scenario_finished" && e["status"] == "failed")
        .unwrap_or_else(|| panic!("no failed scenario: {stream:#?}"));
    assert_eq!(failure["scenario"], 1, "{failure}");
    assert_eq!(failure["failure_kind"], "plugin", "{failure}");
    let text = failure["failure"].as_str().unwrap_or_default();
    assert!(text.contains("I echo \"y\" as \"b\""), "{text}");
    assert!(text.contains("the run was interrupted"), "{text}");
    assert!(!dir.join("late_init").exists(), "the instance was created");
    assert!(
        dir.join("dropped").exists(),
        "the first one was not dropped"
    );
}

/// One echo step, on an instance configured as `body`.
#[cfg(unix)]
fn one_step(name: &str, body: &str) -> SignalledRun {
    let feature = "Feature: f\n  Scenario: s\n    When I echo \"x\" as \"a\"\n";
    echo_run(name, feature, &[("main", body)])
}

#[test]
#[cfg(unix)]
fn an_interrupt_waits_for_the_drop_a_finished_file_has_started() {
    let mut run = one_step(
        "sigint-file-end-drop",
        "end_log: hooks, drop_log: dropped, drop_delay_ms: 3000",
    );
    run.wait_for("hooks", "drop main-");
    run.signal("INT");
    let dir = run.finish_interrupted();
    assert!(
        dir.join("dropped").exists(),
        "exited in the middle of the drop"
    );
}

#[test]
#[cfg(unix)]
fn an_interrupt_waits_for_an_init_in_flight_and_drops_its_instance() {
    let mut run = one_step(
        "sigint-init",
        "init_log: started, init_delay_ms: 3000, drop_log: dropped",
    );
    run.wait_for("started", "init");
    run.signal("INT");
    let dir = run.finish_interrupted();
    assert!(
        dir.join("dropped").exists(),
        "the new instance outlived the run"
    );
}

#[test]
#[cfg(unix)]
fn a_second_signal_does_not_wait_for_an_init_or_a_drop_in_flight() {
    for (name, body, marker) in [
        (
            "sigint-twice-drop",
            "end_log: marker, drop_log: dropped, drop_delay_ms: 20000",
            "drop main-",
        ),
        (
            "sigint-twice-init",
            "init_log: marker, init_delay_ms: 20000, drop_log: dropped",
            "init",
        ),
    ] {
        let mut run = one_step(name, body);
        run.wait_for("marker", marker);
        run.signal("INT");
        run.wait_for("stderr", "cleaning up plugins");
        run.signal("INT");
        let dir = run.finish_interrupted();
        let stderr = read(&dir, "stderr");
        assert!(stderr.contains("second interrupt (SIGINT)"), "{stderr}");
        assert!(!dir.join("dropped").exists(), "{name}: it waited\n{stderr}");
    }
}
