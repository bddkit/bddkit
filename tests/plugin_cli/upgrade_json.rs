//! `bddkit upgrade --json`: the report a program reads, and the upgrade of
//! plugins alone when the binary is already the latest.

use super::{ABI_INDEX, CURRENT, Reply, Sandbox, Stub, abi_upgrade_ready, spawn, text};
use serde_json::Value;
use std::process::Output;

/// Echo 0.1.0 installed, 0.2.0 built for the ABI this binary speaks, and the
/// binary itself the latest release.
fn plugins_only_ready(sandbox: &Sandbox, github: &str, stub: &Stub) {
    sandbox.install_echo(github, stub);
    stub.index(&ABI_INDEX.replace("\"6\"", "\"5\""));
    stub.publish("bddkit/echo-plugin", "0.2.0");
    stub.latest("bddkit/bddkit", CURRENT);
    stub.set(
        &format!("/bddkit/bddkit/releases/tag/v{CURRENT}"),
        Reply::Body(b"release".to_vec()),
    );
}

/// The whole of stdout must be the one object: a stray line fails the parse.
fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|error| panic!("stdout is not one JSON object ({error}): {}", text(out)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn check_json_is_the_plan_and_changes_nothing() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-check");
    abi_upgrade_ready(&sandbox, &github, &stub, 0);
    let lock = sandbox.lock();

    let out = sandbox.upgrade(&github, &["--check", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let plan = report(&out);
    assert_eq!(plan["action"], "upgrade");
    assert_eq!(plan["check"], true);
    assert_eq!(plan["changed"], false);
    assert_eq!(plan["core"]["from"], CURRENT);
    assert_eq!(plan["core"]["to"], "99.0.0");
    assert_eq!(plan["plugins"][0]["name"], "echo");
    assert_eq!(plan["plugins"][0]["from"], "0.1.0");
    assert_eq!(plan["plugins"][0]["to"], "0.2.0");
    assert_eq!(plan["refusals"], serde_json::json!([]));
    assert!(plan.get("error").is_none());
    assert_eq!(sandbox.lock(), lock);
    assert_eq!(sandbox.bin_text(), sandbox.original);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_without_a_release_is_a_refusal_and_still_exit_1() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-blocked");
    abi_upgrade_ready(&sandbox, &github, &stub, 0);
    stub.index(&ABI_INDEX.replace("      \"6\": 0.2.0\n", ""));

    let out = sandbox.upgrade(&github, &["--check", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let plan = report(&out);
    assert_eq!(plan["core"]["to"], "99.0.0");
    assert!(
        plan["refusals"][0]["what"]
            .as_str()
            .is_some_and(|what| what.starts_with("echo ")),
        "{plan}"
    );
    assert!(plan["error"]["message"].as_str().is_some(), "{plan}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_binary_the_installer_did_not_put_there_is_a_refusal_with_the_command() {
    let (_stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-receipt");
    std::fs::remove_file(sandbox.data().join("install.json")).expect("rm");

    let out = sandbox.upgrade(&github, &["--check", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let plan = report(&out);
    assert!(
        plan["refusals"][0]["command"]
            .as_str()
            .is_some_and(|command| command.contains("install.sh")),
        "{plan}"
    );
    assert!(
        plan["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("cargo install")),
        "{plan}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn json_never_asks_so_it_needs_yes() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-yes");
    abi_upgrade_ready(&sandbox, &github, &stub, 0);

    let out = sandbox.upgrade(&github, &["--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(report(&out)["error"]["message"].is_string());
    assert_eq!(sandbox.bin_text(), sandbox.original);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn upgrade_json_says_what_changed_and_rollback_json_what_it_restored() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-core");
    abi_upgrade_ready(&sandbox, &github, &stub, 0);
    let lock = sandbox.lock();

    let out = sandbox.upgrade(&github, &["--yes", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let done = report(&out);
    assert_eq!(done["changed"], true);
    assert_eq!(done["core"]["to"], "99.0.0");
    assert_eq!(done["plugins"][0]["to"], "0.2.0");

    // The new binary here is a script: the kept one runs the rollback.
    let previous = sandbox.data().join("previous/bddkit");
    let out = sandbox.upgrade_as(&previous, &github, &["--rollback", "--check", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let plan = report(&out);
    assert_eq!(plan["action"], "rollback");
    assert_eq!(plan["possible"], true);
    assert_eq!(plan["changed"], false);
    assert_eq!(plan["core"]["from"], "99.0.0");
    assert_eq!(plan["core"]["to"], CURRENT);
    assert_eq!(plan["plugins"][0]["from"], "0.2.0");
    assert_eq!(plan["plugins"][0]["to"], "0.1.0");
    assert_ne!(sandbox.lock(), lock, "a check restores nothing");

    let out = sandbox.upgrade_as(&previous, &github, &["--rollback", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let undone = report(&out);
    assert_eq!(undone["changed"], true);
    assert_eq!(undone["plugins"], plan["plugins"]);
    assert_eq!(sandbox.lock(), lock);

    let out = sandbox.upgrade(&github, &["--rollback", "--check", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let nothing = report(&out);
    assert_eq!(nothing["possible"], false);
    assert!(nothing["refusals"][0]["reason"].is_string(), "{nothing}");

    let out = sandbox.upgrade(&github, &["--rollback", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(report(&out)["error"]["message"].is_string());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plugins_move_on_their_own_when_the_binary_is_the_latest_and_a_rollback_undoes_it() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-plugins-only");
    plugins_only_ready(&sandbox, &github, &stub);
    let lock = sandbox.lock();

    let out = sandbox.upgrade(&github, &["--check", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let plan = report(&out);
    assert!(plan.get("core").is_none(), "{plan}");
    assert_eq!(plan["plugins"][0]["to"], "0.2.0");
    assert_eq!(sandbox.lock(), lock);

    let out = sandbox.upgrade(&github, &["--yes", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(report(&out)["changed"], true);
    assert!(
        sandbox.lock().contains("version: 0.2.0"),
        "{}",
        sandbox.lock()
    );
    assert_eq!(sandbox.bin_text(), sandbox.original, "the binary stays");
    assert_eq!(sandbox.receipt_version(), CURRENT);
    assert!(sandbox.bin_dir_is_clean(), "staging left behind");

    // Nothing newer now: no backup is made, so the rollback above survives.
    let out = sandbox.upgrade(&github, &["--yes", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let again = report(&out);
    assert_eq!(again["changed"], false);
    assert_eq!(again["plugins"], serde_json::json!([]));
    assert!(sandbox.data().join("previous/pending.json").is_file());

    let out = sandbox.upgrade(&github, &["--rollback", "--check", "--json"]);
    let check = report(&out);
    assert_eq!(check["possible"], true, "{check}");
    assert!(check.get("core").is_none(), "{check}");
    assert_eq!(check["plugins"][0]["from"], "0.2.0");

    let out = sandbox.upgrade(&github, &["--rollback", "--yes"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(sandbox.lock(), lock);
    assert_eq!(sandbox.bin_text(), sandbox.original);
    assert_eq!(sandbox.receipt_version(), CURRENT);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_named_version_that_is_installed_is_a_pin_not_a_plugin_refresh() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-pinned");
    plugins_only_ready(&sandbox, &github, &stub);
    let lock = sandbox.lock();

    let out = sandbox.upgrade(&github, &["--yes", "--version", CURRENT]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("already the version"), "{}", text(&out));
    assert_eq!(sandbox.lock(), lock);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lock_file_that_no_longer_parses_does_not_stop_the_rollback() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-broken-lock");
    plugins_only_ready(&sandbox, &github, &stub);
    let lock = sandbox.lock();
    let out = sandbox.upgrade(&github, &["--yes"]);
    assert!(out.status.success(), "{}", text(&out));
    std::fs::write(sandbox.plug.join("plugins.yaml"), "plugin: [").expect("break");

    let out = sandbox.upgrade(&github, &["--rollback", "--yes", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(report(&out)["changed"], true);
    assert_eq!(sandbox.lock(), lock);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rollback_check_in_text_says_what_it_would_do_and_why_not() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("text-rollback-check");
    plugins_only_ready(&sandbox, &github, &stub);

    let out = sandbox.upgrade(&github, &["--rollback", "--check"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("nothing to roll back"),
        "{}",
        text(&out)
    );

    let out = sandbox.upgrade(&github, &["--yes"]);
    assert!(out.status.success(), "{}", text(&out));
    let out = sandbox.upgrade(&github, &["--rollback", "--check"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("echo 0.2.0 → 0.1.0"), "{}", text(&out));
    assert!(text(&out).contains("possible"), "{}", text(&out));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plugins_every_one_refused_by_the_running_binary_are_reported_not_dropped() {
    let (stub, github) = spawn().await;
    let sandbox = Sandbox::new("json-all-refused");
    plugins_only_ready(&sandbox, &github, &stub);
    let lock = sandbox.lock();

    let mut command = sandbox.command(&sandbox.bin, &github, &["--yes", "--force", "--json"]);
    command
        .arg("--bddkit-dir")
        .arg(&sandbox.plug)
        .env("BDDKIT_ECHO_FIXTURE_ABI", "6");
    let out = super::output_retrying(&mut command);
    assert!(out.status.success(), "{}", text(&out));
    let done = report(&out);
    assert_eq!(done["changed"], false, "{done}");
    assert_eq!(done["plugins"], serde_json::json!([]), "{done}");
    assert!(done["refusals"][0]["reason"].is_string(), "{done}");
    assert_eq!(sandbox.lock(), lock);
    assert!(!sandbox.data().join("previous/pending.json").exists());
}
