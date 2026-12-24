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
