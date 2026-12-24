use super::*;
use crate::options::Options;
use crate::plugin::abi;
use crate::plugin::tests::{entry, instance};

#[test]
fn an_instance_is_created_only_on_first_use() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    assert_eq!(
        plugins.registered_count(),
        0,
        "loading must not create instances"
    );
    let (_, result) = plugins
        .call_step(
            "echo",
            "a",
            0,
            0,
            r#"{"args":["x","name"],"debug":false}"#,
            None,
        )
        .expect("dispatch");
    assert_eq!(result.status, abi::Status::Passed);
    assert_eq!(plugins.registered_count(), 1);
}

#[test]
fn a_second_call_reuses_the_same_instance() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let request = r#"{"args":["3"],"debug":false}"#;
    let (_, first) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    let (_, second) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    assert_eq!(first.status, abi::Status::NotYet);
    assert_eq!(second.status, abi::Status::NotYet);
    assert!(
        second.error.unwrap_or_default().contains("2 of 3"),
        "the counter must survive between dispatches, i.e. one instance"
    );
    assert_eq!(plugins.registered_count(), 1);
}

#[test]
fn an_undeclared_instance_is_an_error_naming_the_group() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let error = plugins
        .call_step("echo", "ghost", 0, 0, r#"{"args":[],"debug":false}"#, None)
        .expect_err("not declared");
    assert!(error.contains("ghost") && error.contains("echo"), "{error}");
}

#[test]
fn shutdown_sweeps_what_a_file_never_dropped() {
    // A panicking file loses its World and with it the handles it owned.
    // The registry is what keeps the invariant "no instance outlives the
    // run" resting on one mechanism instead of on discipline.
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    plugins
        .call_step(
            "echo",
            "a",
            0,
            0,
            r#"{"args":["x","n"],"debug":false}"#,
            None,
        )
        .expect("dispatch");
    assert_eq!(plugins.registered_count(), 1);
    plugins.shutdown();
    assert_eq!(plugins.registered_count(), 0);
}

#[test]
fn a_shared_instance_survives_a_failed_dispatch() {
    // The other half of "only a handle this call created is undone": a NUL
    // byte in the payload fails the dispatch before the FFI call, and the
    // shared instance behind it must still be there for the next step.
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    // No handle passed in, so this call is the one that creates the
    // instance — the case where the undo applies at all.
    let error = plugins
        .call_step("echo", "a", 0, 1, "\u{0}", None)
        .expect_err("a NUL byte cannot cross the boundary");
    assert!(error.contains("NUL byte"), "{error}");
    assert_eq!(
        plugins.registered_count(),
        1,
        "a shared instance is not this call's to drop"
    );
    let request = r#"{"args":["2"],"debug":false}"#;
    plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    let (_, after) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    assert_eq!(
        after.status,
        abi::Status::Passed,
        "the counter reached 2, so both calls found the same instance"
    );
}

#[test]
fn a_reset_reaches_a_live_instance_and_an_unknown_handle_is_ignored() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    // Nothing initialised yet: this must be a no-op, not a failure.
    plugins
        .reset_instances(&[(0, 1)])
        .expect("nothing to reset");
    let request = r#"{"args":["2"],"debug":false}"#;
    let (handle, _) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    plugins
        .reset_instances(&[(0, handle)])
        .expect("the fixture resets");
    let (_, after) = plugins
        .call_step("echo", "a", 0, 1, request, Some(handle))
        .expect("dispatch");
    assert_eq!(
        after.status,
        abi::Status::NotYet,
        "the counter restarted, so attempt 1 of 2 is not there yet"
    );
}

/// The fixture refuses its reset when its config says so — the same switch
/// `tests/plugin/` uses to reach the reset-failure path.
fn instance_failing_reset(name: &str) -> InstanceSpec {
    InstanceSpec {
        group: "echo".to_string(),
        name: name.to_string(),
        config: serde_json::json!({ "prefix": "p-", "fail_reset": true }),
        options: Options::default(),
    }
}

#[test]
fn resetting_an_empty_list_touches_nothing() {
    // A file with no plugin steps holds no handles, so its scenario
    // boundaries must not reach an instance ANOTHER file is using. The live
    // instance below is what makes this fail if the reset ever goes back to
    // broadcasting over everything and ignoring its argument.
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let request = r#"{"args":["2"],"debug":false}"#;
    let (handle, _) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    plugins.reset_instances(&[]).expect("nothing to reset");
    let (_, after) = plugins
        .call_step("echo", "a", 0, 1, request, Some(handle))
        .expect("dispatch");
    assert_eq!(
        after.status,
        abi::Status::Passed,
        "the counter reached 2, so nothing reset it"
    );
}

#[test]
fn resetting_reaches_only_the_listed_instances() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-")), instance("b", Some("o-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let request = r#"{"args":["2"],"debug":false}"#;
    let (a, _) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    let (b, _) = plugins
        .call_step("echo", "b", 0, 1, request, None)
        .expect("dispatch");

    // Reset only `a`. `b`'s counter must survive, which is the whole point:
    // one file's scenario boundary must not clear another's instance.
    plugins.reset_instances(&[(0, a)]).expect("reset a");

    let (_, after_a) = plugins
        .call_step("echo", "a", 0, 1, request, Some(a))
        .expect("dispatch");
    assert_eq!(
        after_a.status,
        abi::Status::NotYet,
        "a restarted at attempt 1 of 2"
    );
    let (_, after_b) = plugins
        .call_step("echo", "b", 0, 1, request, Some(b))
        .expect("dispatch");
    assert_eq!(
        after_b.status,
        abi::Status::Passed,
        "b kept its count and reached 2"
    );
}

#[test]
fn a_reset_the_plugin_refuses_names_the_instance() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance_failing_reset("bad")],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let (handle, _) = plugins
        .call_step(
            "echo",
            "bad",
            0,
            0,
            r#"{"args":["x","n"],"debug":false}"#,
            None,
        )
        .expect("dispatch");
    let error = plugins
        .reset_instances(&[(0, handle)])
        .expect_err("refused");
    assert!(error.contains("echo.bad"), "{error}");
    assert!(error.contains("refuses to reset"), "{error}");
}

#[test]
fn every_created_handle_is_registered_for_sweeping() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    assert_eq!(plugins.registered_count(), 0, "loading creates nothing");
    let (handle, _) = plugins
        .call_step(
            "echo",
            "a",
            0,
            0,
            r#"{"args":["x","name"],"debug":false}"#,
            None,
        )
        .expect("dispatch");
    assert_eq!(plugins.registered_count(), 1);
    plugins.drop_instances(&[(0, handle)]);
    assert_eq!(plugins.registered_count(), 0, "dropping deregisters");
}

#[test]
fn dropping_an_unregistered_handle_is_a_no_op() {
    // `run_file` drops its owned handles on every exit path, including
    // after `shutdown` has already run in a torn-down test.
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    plugins.drop_instances(&[(0, 999)]);
    assert_eq!(plugins.registered_count(), 0);
}

#[test]
fn a_shared_instance_is_reused_across_calls() {
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let request = r#"{"args":["3"],"debug":false}"#;
    let (first, _) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    let (second, result) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    assert_eq!(first, second, "a shared plugin answers with one instance");
    assert!(
        result.error.unwrap_or_default().contains("2 of 3"),
        "the counter survived, so it is the same instance"
    );
    assert_eq!(plugins.registered_count(), 1);
}

#[test]
fn a_supplied_handle_is_used_without_creating_another() {
    // Partial: the echo fixture is `shared`, so a `call_step` that ignored
    // `existing` entirely would still find the one shared handle and pass
    // this. What closes it is the `per_worker` fixture, out of process, in
    // `tests/plugin/groups.rs::two_files_get_different_per_worker_instances`.
    let plugins = Plugins::load(
        vec![entry()],
        &[instance("a", Some("p-"))],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    let request = r#"{"args":["3"],"debug":false}"#;
    let (handle, _) = plugins
        .call_step("echo", "a", 0, 1, request, None)
        .expect("dispatch");
    let (same, result) = plugins
        .call_step("echo", "a", 0, 1, request, Some(handle))
        .expect("dispatch");
    assert_eq!(same, handle);
    assert!(result.error.unwrap_or_default().contains("2 of 3"));
    assert_eq!(plugins.registered_count(), 1, "no second instance");
}

const BOTH_MODES: [abi::Concurrency; 2] = [abi::Concurrency::Shared, abi::Concurrency::PerWorker];
const ECHO: &str = r#"{"args":["x","n"],"debug":false}"#;

/// The echo plugin with its manifest's mode replaced: the fixture declares
/// `shared`, and its environment switch would reach every test of the process.
fn plugins_in(mode: abi::Concurrency, instances: &[InstanceSpec]) -> Plugins {
    let mut plugins = Plugins::load(
        vec![entry()],
        instances,
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("loads");
    plugins.libs[0].manifest.concurrency = mode;
    plugins
}

/// An empty directory for one test's markers.
fn marker_dir(test: &str, mode: abi::Concurrency) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bddkit-{test}-{mode:?}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn wait_until(what: &str, holds: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !holds() {
        assert!(std::time::Instant::now() < deadline, "never saw {what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn no_instance_is_created_after_a_shutdown() {
    for mode in BOTH_MODES {
        let plugins = plugins_in(
            mode,
            &[instance("a", Some("p-")), instance("b", Some("o-"))],
        );
        plugins
            .call_step("echo", "a", 0, 0, ECHO, None)
            .expect("dispatch");
        plugins.shutdown();
        // `a` was live and has just been dropped, `b` was never used.
        for name in ["a", "b"] {
            let error = plugins
                .call_step("echo", name, 0, 0, ECHO, None)
                .expect_err("the registry is closed");
            assert!(error.contains("interrupted"), "{mode:?} {name}: {error}");
            assert!(error.contains(&format!("resources.echo.{name}")), "{error}");
        }
        assert_eq!(plugins.registered_count(), 0, "{mode:?}");
    }
}

#[test]
fn a_shutdown_waits_for_an_init_in_flight_and_drops_what_it_made() {
    for mode in BOTH_MODES {
        let dir = marker_dir("init-in-flight", mode);
        let (started, dropped) = (dir.join("init"), dir.join("drop"));
        let mut slow = instance("a", Some("p-"));
        slow.config = serde_json::json!({
            "prefix": "p-", "init_delay_ms": 1500, "init_log": started, "drop_log": dropped,
        });
        let plugins = plugins_in(mode, &[slow]);
        std::thread::scope(|scope| {
            let step = scope.spawn(|| plugins.call_step("echo", "a", 0, 0, ECHO, None));
            wait_until("the init start", || started.exists());
            plugins.shutdown();
            assert!(dropped.exists(), "{mode:?}: shutdown left before the drop");
            let error = step.join().expect("no panic").expect_err("refused");
            assert!(error.contains("interrupted"), "{mode:?}: {error}");
        });
        assert_eq!(plugins.registered_count(), 0, "{mode:?}");
    }
}

#[test]
fn a_shutdown_waits_for_a_drop_in_flight() {
    for mode in BOTH_MODES {
        let dropped = marker_dir("drop-in-flight", mode).join("drop");
        let mut slow = instance("a", Some("p-"));
        slow.config = serde_json::json!({
            "prefix": "p-", "drop_delay_ms": 500, "drop_log": dropped,
        });
        let plugins = plugins_in(mode, &[slow]);
        let (handle, _) = plugins
            .call_step("echo", "a", 0, 0, ECHO, None)
            .expect("dispatch");
        std::thread::scope(|scope| {
            scope.spawn(|| plugins.drop_instances(&[(0, handle)]));
            // The handle leaves the registry before the plugin is called.
            wait_until("the drop start", || plugins.registered_count() == 0);
            plugins.shutdown();
            assert!(dropped.exists(), "{mode:?}: shutdown left before the drop");
        });
    }
}

#[test]
fn a_call_that_fails_or_panics_does_not_leave_the_shutdown_waiting() {
    // No prefix: `load_collecting` keeps the refusal and the init fails.
    let plugins = Plugins::load_collecting(
        vec![entry()],
        &[instance("a", None)],
        &["echo".into()],
        1,
        &Options::default(),
    )
    .expect("the library loads");
    plugins
        .call_step("echo", "a", 0, 0, ECHO, None)
        .expect_err("the init is refused");
    let panicked = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _in_flight = plugins.registry.begin_init();
                panic!("in the middle of a plugin call");
            })
            .join()
    });
    assert!(panicked.is_err());
    assert_eq!(plugins.registry.lock().in_flight, 0);
    plugins.shutdown();
}
