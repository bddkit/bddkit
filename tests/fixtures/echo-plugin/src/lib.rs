//! Fixture plugin for the host test suite, and the worked example for
//! docs/plugin-authoring/. It claims the group "echo".

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A handle is an index into this table, never a pointer: a `u64` cannot be
/// dangled by the host and needs no `Send` reasoning on either side.
static INSTANCES: Mutex<Option<HashMap<u64, Instance>>> = Mutex::new(None);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

struct Instance {
    prefix: String,
    attempts: u64,
    /// Instance-config-driven, not an env var: `std::env::set_var` is `unsafe`
    /// in edition 2024 and process-global, so it would race every other test.
    fail_reset: bool,
    /// Same reasoning: a path to write a marker file to when this instance is
    /// dropped, so a host test can observe `bddkit_drop_instance` from outside
    /// the process without an env var.
    drop_log: Option<String>,
    /// A path the end hooks append a line to, so a host test can see from
    /// outside the process which hooks were called, and in which order.
    end_log: Option<String>,
    /// Milliseconds `bddkit_drop_instance` waits, so a test can keep an
    /// interrupt's cleanup running while a file still ends.
    drop_delay_ms: u64,
}

/// Deliberately called OUTSIDE `guard`, and safe there only because it
/// provably cannot panic: `CString::new` returns a `Result`, and the fallback
/// literal has no interior NUL. Anything you add here must keep that property.
fn out(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| {
            CString::new("{\"ok\":false,\"error\":\"NUL in reply\"}").expect("literal")
        })
        .into_raw()
}

/// Called INSIDE `guard` at every call site. `to_string_lossy` cannot panic
/// today, but the guard must not depend on that: replacing it with something
/// that rejects invalid UTF-8 by unwrapping is a natural-looking edit, and
/// outside the guard it would unwind straight across the FFI boundary.
fn input(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// A panic must never unwind across the FFI boundary — that is undefined
/// behaviour, and the host cannot install this guard on the plugin's behalf.
fn guard(envelope_kind: &str, body: impl FnOnce() -> String) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(reply) => out(reply),
        Err(_) => out(match envelope_kind {
            "dispatch" => r#"{"status":"fatal","error":"the plugin panicked"}"#.to_string(),
            _ => r#"{"ok":false,"error":"the plugin panicked"}"#.to_string(),
        }),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_abi_version() -> u32 {
    // Set on the CHILD by a test (`Command::env`): a library built for another
    // ABI, without a second build of the fixture.
    std::env::var("BDDKIT_ECHO_FIXTURE_ABI")
        .ok()
        .and_then(|abi| abi.parse().ok())
        .unwrap_or(8)
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_manifest() -> *mut c_char {
    // Guarded even though a constant string cannot panic: "every export is
    // guarded" is an invariant a reader can check, "this one happens to be
    // safe" is a judgement each future edit has to make again.
    guard("envelope", || {
        serde_json::json!({
            "name": "echo", "version": "0.1.0", "groups": ["echo"],
            // `BDDKIT_ECHO_FIXTURE_MODE=per_worker` (set on the CHILD) declares the
            // mode a plugin with per-file state needs, for the tests of the order
            // in which a file ends.
            "concurrency": if std::env::var("BDDKIT_ECHO_FIXTURE_MODE").as_deref() == Ok("per_worker") { "per_worker" } else { "shared" },
            // What a suite with no `resources.echo` section gets: one instance
            // named `default`, built from this body. Every key an instance
            // needs must be here — the host validates it at load like any
            // declared instance, and a body this plugin's own
            // `bddkit_validate_config` refuses fails the load.
            "implicit_instance": {"echo": {"prefix": "implicit-"}},
            "fields": {"echo": [
                {"name": "prefix", "required": true, "type": "string",
                 "description": "prepended to every echoed value", "example": "p-"},
                {"name": "loud", "type": "boolean",
                 "description": "upper-cases what is echoed", "example": "true"},
                {"name": "probe_error",
                 "description": "message bddkit_probe_config answers with; omit to probe clean"},
                {"name": "note",
                 "description": "a value validate_config declares secret; with note_refuse it also quotes it in a refusal"},
                {"name": "note_refuse", "type": "boolean",
                 "description": "refuse the config, quoting note"},
                {"name": "detail",
                 "description": "text validate_config answers with on an ok reply"},
                {"name": "probe_note",
                 "description": "a value bddkit_probe_config declares secret"},
                {"name": "probe_detail",
                 "description": "text bddkit_probe_config answers with on an ok reply"}
            ]}
        })
        .to_string()
    })
}

/// The one env switch in this fixture, like the worker's: a manifest body is
/// fixed, so only the environment can make it declare a group its pattern
/// does not have.
fn secret_group() -> usize {
    if std::env::var_os("BDDKIT_ECHO_FIXTURE_BAD_SECRET_GROUP").is_some() {
        3
    } else {
        2
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_list_steps() -> *mut c_char {
    guard("envelope", || {
        serde_json::json!([
            { "pattern": r#"^I echo "(?P<value>[^"]*)" as "(?P<variable>[^"]*)"$"#, "group": "echo", "kind": "action",
              "description": "echoes its argument back into a variable, prefixed by the instance config" },
            { "pattern": r#"^the echo counter should reach (?P<count>\d+)$"#, "group": "echo", "kind": "assertion",
              "description": "asserts the instance has served this many steps" },
            { "pattern": r#"^the echo should fail$"#, "group": "echo", "kind": "assertion" },
            { "pattern": r#"^I echo the directories$"#, "group": "echo", "kind": "action",
              "description": "writes a marker file into artifacts_dir and another into workspace_dir" },
            { "pattern": r#"^the echo should fail with json$"#, "group": "echo", "kind": "assertion",
              "description": "fails with a JSON diagnostic holding a token" },
            { "pattern": r#"^the echo should fail quoting "(?P<value>[^"]*)"$"#, "group": "echo", "kind": "assertion",
              "description": "fails with an error that quotes its argument" },
            { "pattern": r#"^I echo evidence$"#, "group": "echo", "kind": "action",
              "description": "passes, reporting a text, a file inside artifacts_dir and a file outside it as diagnostics" },
            { "pattern": r#"^I echo the evidence hint$"#, "group": "echo", "kind": "action",
              "description": "publishes the request's evidence flag as the variable echo_hint" },
            { "pattern": r#"^I echo a declared secret and a typed file$"#, "group": "echo", "kind": "action",
              "description": "passes, declaring a secret, quoting it in a diagnostic and reporting a file with its media type" },
            { "pattern": r#"^the echo should fail declaring "(?P<value>[^"]*)" secret$"#, "group": "echo", "kind": "assertion",
              "description": "fails with an error quoting its argument, which it also declares as a secret" },
            { "pattern": r#"^the echo should not be ready yet declaring "(?P<value>[^"]*)" secret$"#, "group": "echo", "kind": "assertion",
              "description": "answers not_yet, quoting its argument, which it also declares as a secret, and the request's evidence flag" },
            { "pattern": r#"^I echo "(?P<user>[^"]*)" with password "(?P<password>[^"]*)"$"#, "group": "echo", "kind": "action",
              "secret_groups": [secret_group()],
              "description": "fails quoting its password, which the step spec marks secret" },
            { "pattern": r#"^I echo the vars$"#, "group": "echo", "kind": "action", "wants_vars": true,
              "description": "publishes the request's vars as the variable echo_vars, as JSON" },
            { "pattern": r#"^I echo the vars without asking$"#, "group": "echo", "kind": "action",
              "description": "publishes the request's vars as echo_vars though it did not ask for them" },
            { "pattern": r#"^I echo the raw doc string:$"#, "group": "echo", "kind": "action", "raw_docstring": true,
              "description": "publishes its doc string as echo_doc, which the host did not interpolate" },
            { "pattern": r#"^I echo the plain doc string:$"#, "group": "echo", "kind": "action",
              "description": "publishes its doc string as echo_doc, interpolated as for any step" },
            { "pattern": r#"^I echo validated "(?P<value>[^"]*)"$"#, "group": "echo", "kind": "action",
              "description": "passes; its validate_step refuses the argument bad, panics on panic, replies malformed on malformed and refuses without a message on noerror" },
            { "pattern": r#"^I echo validated doc string:$"#, "group": "echo", "kind": "action",
              "description": "passes; its validate_step refuses a doc string that still holds an uninterpolated <<" },
            { "pattern": r#"^I echo one piece of evidence(?: for "(?P<value>[^"]*)")?$"#, "group": "echo", "kind": "action",
              "description": "passes, reporting exactly one text diagnostic; an optional \"for\" argument gives the step a slot" },
            { "expression": "I echo the number {n:uint}", "group": "echo", "kind": "action",
              "description": "publishes its args, joined by |, as echo_args; its validate_step refuses 13" },
            { "expression": "the echo should fail with key {key:secret}", "group": "echo", "kind": "assertion",
              "description": "fails with an error that quotes its key" },
            { "expression": "I send the echo", "group": "echo", "kind": "action", "writes": ["exchange"],
              "description": "passes; sets no variable, and says so by declaring what it writes" },
            { "expression": "I keep the echo as {name}", "group": "echo", "kind": "action",
              "reads": ["exchange"], "sets_vars": ["{name}"],
              "description": "publishes the variable it names, read out of the last exchange" },
            { "expression": "the echo exchange should be kept", "group": "echo", "kind": "assertion", "reads": ["exchange"],
              "description": "passes; reads the last exchange and sets nothing" },
            { "expression": "I spread the echo over {prefix}", "group": "echo", "kind": "action",
              "reads": ["exchange"], "sets_vars": ["echo_spread", "{prefix}_*"],
              "description": "publishes echo_spread and <prefix>_one" },
            { "pattern": r#"^I keep the echo slot "(?P<slot>[^"]*)" as "(?P<name>[^"]*)"$"#, "group": "echo", "kind": "action",
              "reads": ["slot:{slot}"], "sets_vars": ["{name}"],
              "description": "publishes the variable it names, read out of a named slot" },
            { "pattern": r#"^the echo answers:$"#, "group": "echo", "kind": "assertion",
              "description": "replies with its doc string verbatim, whatever it holds: a structured diagnostic, a scan item, any status" },
            { "pattern": r#"^the echo answers by attempt:$"#, "group": "echo", "kind": "assertion",
              "description": "its doc string is a JSON list of replies, one per attempt, the last one repeating; every reply carries the request's attempt as its error, and a passing one as echo_attempt" },
            { "pattern": r#"^I echo the source directory as "(?P<mode>[^"]*)"$"#, "group": "echo", "kind": "action",
              "description": "publishes the request's source_dir as echo_source_dir; its validate_step refuses it, quoting source_dir, for the mode refuse" },
            { "pattern": r#"^the echo should not be heard$"#, "group": "echo", "kind": "assertion", "negative": true,
              "description": "passes; a negative assertion" },
            { "pattern": r#"^I echo a pause$"#, "group": "echo", "kind": "action", "utility": true,
              "description": "passes; a utility step" }
        ])
        .to_string()
    })
}

/// An `ok` config reply carrying the config's `detail_key` as its `detail`
/// and its `secret_key` as a secret.
fn reply_with(value: &serde_json::Value, detail_key: &str, secret_key: &str) -> String {
    let mut reply = serde_json::json!({"ok": true});
    if let Some(detail) = value["config"][detail_key].as_str() {
        reply["detail"] = detail.into();
    }
    if let Some(note) = value["config"][secret_key].as_str() {
        reply["secrets"] = serde_json::json!([note]);
    }
    reply.to_string()
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_validate_config(request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let raw = input(request);
        let value: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return serde_json::json!({"ok": false, "error": e.to_string()}).to_string(),
        };
        if value["config"]["prefix"].as_str().is_none() {
            return r#"{"ok":false,"error":"echo instance requires a string \"prefix\""}"#
                .to_string();
        }
        // A refusal that quotes the offending value, as a careless plugin's
        // would: the host must not let it print a secret from the config.
        if let Some(password) = value["config"]["password"].as_str() {
            return serde_json::json!({
                "ok": false,
                "error": format!("echo instance refuses the password {password:?}"),
            })
            .to_string();
        }
        // ABI 4: `note` is a secret the plugin declares, under a name no
        // privacy word matches, so only the reply's `secrets` can hide it.
        if let Some(note) = value["config"]["note"].as_str()
            && value["config"]["note_refuse"].as_bool() == Some(true)
        {
            return serde_json::json!({
                "ok": false,
                "error": format!("echo instance refuses the note {note:?}"),
                "secrets": [note],
            })
            .to_string();
        }
        // A reply that does not fit the contract (`detail` is a number) but
        // still declares a secret: the host must record it before it quotes
        // the reply in its error.
        if let Some(note) = value["config"]["note"].as_str()
            && value["config"]["malformed"].as_bool() == Some(true)
        {
            return serde_json::json!({"ok": true, "detail": 5, "secrets": [note]}).to_string();
        }
        // The half a manifest's `type` exists for: this key is a boolean, and a
        // plugin holding that line is what turns the host writing `'false'`
        // into a refusal the author of the config can do nothing about. The
        // manifest declares `"type": "boolean"` so the host writes `false`.
        match &value["config"]["loud"] {
            serde_json::Value::Null | serde_json::Value::Bool(_) => {
                reply_with(&value, "detail", "note")
            }
            _ => r#"{"ok":false,"error":"echo instance's \"loud\" must be true or false"}"#
                .to_string(),
        }
    })
}

/// Optional: the live half of the config contract. `validate_config` above is
/// pure and offline because the host runs it eagerly for every declared
/// instance; this one is allowed to be slow and to open a connection, and runs
/// only when somebody asks. Echo has nothing to reach, so the failure branch
/// is config-driven — a real plugin puts its client here.
#[unsafe(no_mangle)]
pub extern "C" fn bddkit_probe_config(request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let raw = input(request);
        let value: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return serde_json::json!({"ok": false, "error": e.to_string()}).to_string(),
        };
        match value["config"]["probe_error"].as_str() {
            Some(error) => serde_json::json!({"ok": false, "error": error}).to_string(),
            None => reply_with(&value, "probe_detail", "probe_note"),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_init_instance(request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let raw = input(request);
        let value: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return serde_json::json!({"ok": false, "error": e.to_string()}).to_string(),
        };
        let Some(prefix) = value["config"]["prefix"].as_str() else {
            return r#"{"ok":false,"error":"echo instance requires a string \"prefix\""}"#
                .to_string();
        };
        // A slow init, as one that opens a session or starts a driver is. The
        // marker is written first, so a test knows the call is in flight.
        if let Some(path) = value["config"]["init_log"].as_str() {
            let _ = std::fs::write(path, "init");
        }
        let init_delay_ms = value["config"]["init_delay_ms"].as_u64().unwrap_or(0);
        std::thread::sleep(std::time::Duration::from_millis(init_delay_ms));
        let fail_reset = value["config"]["fail_reset"].as_bool().unwrap_or(false);
        let drop_log = value["config"]["drop_log"].as_str().map(str::to_string);
        let end_log = value["config"]["end_log"].as_str().map(str::to_string);
        let drop_delay_ms = value["config"]["drop_delay_ms"].as_u64().unwrap_or(0);
        let handle = NEXT_HANDLE.fetch_add(1, Ordering::SeqCst);
        let mut guard = INSTANCES.lock().expect("instances");
        guard.get_or_insert_with(HashMap::new).insert(
            handle,
            Instance {
                prefix: prefix.to_string(),
                attempts: 0,
                fail_reset,
                drop_log,
                end_log,
                drop_delay_ms,
            },
        );
        serde_json::json!({"ok": true, "handle": handle}).to_string()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_dispatch(
    handle: u64,
    step_index: u32,
    request: *const c_char,
) -> *mut c_char {
    guard("dispatch", move || {
        let raw = input(request);
        let value: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                return serde_json::json!({"status": "fatal", "error": e.to_string()}).to_string();
            }
        };
        let args: Vec<String> = value["args"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();

        let mut guard = INSTANCES.lock().expect("instances");
        let table = guard.get_or_insert_with(HashMap::new);
        let Some(instance) = table.get_mut(&handle) else {
            return serde_json::json!({"status": "fatal", "error": "unknown handle"}).to_string();
        };

        match step_index {
            0 => {
                let name = args.get(1).cloned().unwrap_or_default();
                let value = format!("{}{}", instance.prefix, args.first().cloned().unwrap_or_default());
                serde_json::json!({"status": "passed", "vars": {name: value}}).to_string()
            }
            1 => {
                instance.attempts += 1;
                let target: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
                if instance.attempts >= target {
                    // A variable published from an assertion is only kept when
                    // the assertion finally passes.
                    serde_json::json!({
                        "status": "passed",
                        "vars": {"echo_attempts": instance.attempts.to_string()}
                    })
                    .to_string()
                } else {
                    serde_json::json!({
                        "status": "not_yet",
                        "vars": {"echo_attempts": "leaked"},
                        "error": format!("counter is {} of {target}", instance.attempts)
                    })
                    .to_string()
                }
            }
            2 => serde_json::json!({
                "status": "fatal",
                "error": "the echo step was asked to fail",
                "diagnostics": [
                    {"title": "echo state", "kind": "text",
                     "content": format!("prefix={} attempts={}", instance.prefix, instance.attempts)}
                ]
            })
            .to_string(),
            3 => {
                // Evidence lands where the host said, so a test can look there.
                for (key, file) in [("artifacts_dir", "artifact.txt"), ("workspace_dir", "workspace.txt")] {
                    let dir = std::path::Path::new(value[key].as_str().unwrap_or_default());
                    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(dir.join(file), key)) {
                        return serde_json::json!({"status": "fatal", "error": e.to_string()}).to_string();
                    }
                }
                serde_json::json!({"status": "passed"}).to_string()
            }
            4 => serde_json::json!({
                "status": "fatal",
                "error": "the echo step failed with evidence",
                "diagnostics": [
                    {"title": "response", "kind": "json",
                     "content": r#"{"user": "ann", "token": "Zd1", "refresh_token": "diag-refresh-token-1"}"#}
                ]
            })
            .to_string(),
            5 => serde_json::json!({
                "status": "fatal",
                "error": format!("the echo quoted {}", args.first().cloned().unwrap_or_default()),
            })
            .to_string(),
            6 => {
                // One file the host already owns the directory of, one it does not.
                let mut paths = Vec::new();
                for (key, file) in [("artifacts_dir", "inside.txt"), ("workspace_dir", "outside.txt")] {
                    let dir = std::path::Path::new(value[key].as_str().unwrap_or_default());
                    let path = dir.join(file);
                    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, "marker")) {
                        return serde_json::json!({"status": "fatal", "error": e.to_string()}).to_string();
                    }
                    paths.push(path.display().to_string());
                }
                serde_json::json!({
                    "status": "passed",
                    "diagnostics": [
                        {"title": "echo state", "kind": "text", "content": format!("prefix={}", instance.prefix)},
                        {"title": "inside", "kind": "text", "path": paths[0]},
                        {"title": "outside", "kind": "text", "path": paths[1]}
                    ]
                })
                .to_string()
            }
            7 => {
                let hint = value["evidence"].as_bool().unwrap_or(false).to_string();
                serde_json::json!({"status": "passed", "vars": {"echo_hint": hint}}).to_string()
            }
            8 => {
                let dir = std::path::Path::new(value["artifacts_dir"].as_str().unwrap_or_default());
                let path = dir.join("shot.bin");
                if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, "png")) {
                    return serde_json::json!({"status": "fatal", "error": e.to_string()}).to_string();
                }
                serde_json::json!({
                    "status": "passed",
                    "secrets": ["declared-secret-value"],
                    "diagnostics": [
                        {"title": "quote", "kind": "text", "content": "token declared-secret-value"},
                        {"title": "shot", "kind": "image", "path": path.display().to_string(),
                         "media_type": "image/png"}
                    ]
                })
                .to_string()
            }
            9 => {
                let secret = args.first().cloned().unwrap_or_default();
                serde_json::json!({
                    "status": "fatal",
                    "secrets": [secret],
                    "error": format!("the echo leaked {secret}"),
                })
                .to_string()
            }
            10 => {
                let secret = args.first().cloned().unwrap_or_default();
                let evidence = value["evidence"].as_bool().unwrap_or(false);
                serde_json::json!({
                    "status": "not_yet",
                    "secrets": [secret],
                    "error": format!("not ready {secret} evidence={evidence}"),
                })
                .to_string()
            }
            11 => serde_json::json!({
                "status": "fatal",
                "error": format!("the echo was given {}", args.get(1).cloned().unwrap_or_default()),
            })
            .to_string(),
            12 | 13 => serde_json::json!({
                "status": "passed",
                "vars": {"echo_vars": value["vars"].to_string()}
            })
            .to_string(),
            14 | 15 => serde_json::json!({
                "status": "passed",
                "vars": {"echo_doc": value["docstring"].as_str().unwrap_or_default().trim()}
            })
            .to_string(),
            16 | 17 => serde_json::json!({"status": "passed"}).to_string(),
            18 => serde_json::json!({
                "status": "passed",
                "diagnostics": [{"title": "echo state", "kind": "text", "content": "one"}]
            })
            .to_string(),
            19 => serde_json::json!({"status": "passed", "vars": {"echo_args": args.join("|")}})
                .to_string(),
            20 => serde_json::json!({
                "status": "fatal",
                "error": format!("the echo saw {}", args.first().cloned().unwrap_or_default()),
            })
            .to_string(),
            21 | 23 | 29 => serde_json::json!({"status": "passed"}).to_string(),
            22 => {
                let name = args.first().cloned().unwrap_or_default();
                serde_json::json!({"status": "passed", "vars": {name: "kept"}}).to_string()
            }
            24 => {
                let family = format!("{}_one", args.first().cloned().unwrap_or_default());
                serde_json::json!({"status": "passed", "vars": {"echo_spread": "1", family: "1"}})
                    .to_string()
            }
            25 => {
                let name = args.get(1).cloned().unwrap_or_default();
                serde_json::json!({"status": "passed", "vars": {name: "kept"}}).to_string()
            }
            26 => value["docstring"].as_str().unwrap_or_default().trim().to_string(),
            27 => {
                let attempt = value["attempt"].as_u64().unwrap_or(0);
                let script: Vec<serde_json::Value> =
                    serde_json::from_str(value["docstring"].as_str().unwrap_or_default().trim())
                        .unwrap_or_default();
                let index = (attempt as usize).saturating_sub(1).min(script.len().saturating_sub(1));
                let mut reply = script.get(index).cloned().unwrap_or_default();
                reply["error"] = format!("attempt {attempt}").into();
                reply["vars"] = serde_json::json!({"echo_attempt": attempt.to_string()});
                reply.to_string()
            }
            28 => serde_json::json!({
                "status": "passed",
                "vars": {"echo_source_dir": value["source_dir"]},
            })
            .to_string(),
            // `I echo a pause`.
            30 => r#"{"status":"passed"}"#.to_string(),
            other => {
                serde_json::json!({"status": "fatal", "error": format!("unknown step {other}")})
                    .to_string()
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_validate_step(step_index: u32, request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let value: serde_json::Value = serde_json::from_str(&input(request)).unwrap_or_default();
        let refuse = |why: &str| serde_json::json!({"ok": false, "error": why}).to_string();
        let doc = value["docstring"].as_str().unwrap_or_default();
        match (step_index, value["args"][0].as_str()) {
            (16, Some("bad")) => refuse("the echo refuses \"bad\""),
            (16, Some("panic")) => panic!("the echo validator exploded"),
            (16, Some("malformed")) => "not json".to_string(),
            (16, Some("noerror")) => r#"{"ok":false}"#.to_string(),
            (19, Some("13")) => refuse("the echo refuses 13"),
            (28, Some("refuse")) => refuse(&format!(
                "source_dir={}",
                value["source_dir"].as_str().unwrap_or_default()
            )),
            (17, _) if doc.contains("<<") => {
                refuse("the doc string reached validation uninterpolated")
            }
            _ => r#"{"ok":true}"#.to_string(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_reset_scenario(handle: u64) -> *mut c_char {
    guard("envelope", move || {
        let mut guard = INSTANCES.lock().expect("instances");
        let Some(instance) = guard.get_or_insert_with(HashMap::new).get_mut(&handle) else {
            return r#"{"ok":true}"#.to_string();
        };
        if instance.fail_reset {
            return r#"{"ok":false,"error":"the echo instance refuses to reset"}"#.to_string();
        }
        instance.attempts = 0;
        r#"{"ok":true}"#.to_string()
    })
}

/// What this instance adds to a failure dump. `BDDKIT_ECHO_FIXTURE_CONTEXT`
/// (set on the CHILD by a test) picks a bad reply instead: `panic`, `null`,
/// `malformed` (valid JSON of the wrong shape, still declaring a secret),
/// `empty` (no diagnostics), `error` (an envelope that says it failed),
/// `flagged` (diagnostics marked `evidence`, one without the mark).
#[unsafe(no_mangle)]
pub extern "C" fn bddkit_failure_context(handle: u64) -> *mut c_char {
    let mode = std::env::var("BDDKIT_ECHO_FIXTURE_CONTEXT").unwrap_or_default();
    if mode == "null" {
        return std::ptr::null_mut();
    }
    guard("envelope", move || {
        let guard = INSTANCES.lock().expect("instances");
        let prefix = guard
            .as_ref()
            .and_then(|instances| instances.get(&handle))
            .map_or_else(String::new, |instance| instance.prefix.clone());
        match mode.as_str() {
            "panic" => panic!("the echo context exploded"),
            "malformed" => r#"{"diagnostics":"nope","secrets":["context-malformed-secret"]}"#
                .to_string(),
            "empty" => r#"{"diagnostics":[]}"#.to_string(),
            "error" => r#"{"ok":false,"error":"the echo context refused context-error-secret","secrets":["context-error-secret"]}"#.to_string(),
            "flagged" => {
                let file = std::env::temp_dir()
                    .join(format!("bddkit-echo-context-{}-{handle}.png", std::process::id()));
                std::fs::write(&file, "png").expect("write the context file");
                serde_json::json!({"secrets": [format!("ctx-secret-{prefix}")], "diagnostics": [
                    {"title": "flagged", "kind": "text", "evidence": true,
                     "content": format!("{prefix} holds ctx-secret-p- and ctx-secret-o-")},
                    {"title": "unflagged", "kind": "text", "content": "console only"},
                    {"title": "relative", "kind": "image", "path": "shot.png", "evidence": true},
                    {"title": "file", "kind": "image", "path": file, "evidence": true},
                ]})
                .to_string()
            }
            _ => serde_json::json!({"diagnostics": [
                {"title": "echo context", "kind": "text", "content": format!("context of {prefix}")},
                {"title": "echo context json", "kind": "json",
                 "content": r#"{"password":"context-pass-123"}"#},
            ]})
            .to_string(),
        }
    })
}

/// What an end hook returns. `BDDKIT_ECHO_FIXTURE_HOOK` (set on the CHILD by a
/// test) picks the reply: `video` (a file in `artifacts_dir`; unset, the reply
/// is an empty envelope, so a test that did not ask sees no media),
/// `url` (a link whose query is declared secret), `refuse` (`ok: false` beside
/// a file), `mixed` (a text diagnostic and a link with a scheme that is not
/// http, each beside a file), `malformed`
/// (not JSON, after declaring a secret).
fn end_hook(hook: &str, handle: u64, request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let value: serde_json::Value = serde_json::from_str(&input(request)).unwrap_or_default();
        let log = {
            let guard = INSTANCES.lock().expect("instances");
            guard
                .as_ref()
                .and_then(|instances| instances.get(&handle))
                .and_then(|instance| Some((instance.end_log.clone()?, instance.prefix.clone())))
        };
        if let Some((path, prefix)) = log
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            use std::io::Write;
            let _ = writeln!(file, "{hook} {prefix}");
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64);
        // The file is written only by the replies that name it.
        let video = || {
            let name = format!("{hook}.mp4");
            let dir = std::path::Path::new(value["artifacts_dir"].as_str().unwrap_or_default());
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join(&name), b"not really a video");
            serde_json::json!({
                "title": "Video", "kind": "video", "path": name, "started_at_unix_ms": now,
            })
        };
        match std::env::var("BDDKIT_ECHO_FIXTURE_HOOK")
            .unwrap_or_default()
            .as_str()
        {
            "url" => {
                serde_json::json!({"ok": true, "secrets": ["hook-url-secret"], "diagnostics": [
                    {"title": "Video", "kind": "video", "started_at_unix_ms": now,
                     "url": "https://media.example.test/v.mp4?token=hook-url-secret"},
                ]})
            }
            "refuse" => serde_json::json!({"ok": false,
                "error": "the echo hook refused with hook-error-secret",
                "secrets": ["hook-error-secret"], "diagnostics": [video()]}),
            "mixed" => serde_json::json!({"ok": true, "diagnostics": [
                {"title": "Notes", "kind": "text", "content": "not a file"},
                {"title": "Ftp", "kind": "video", "url": "ftp://media.example.test/v.mp4"},
                video(),
            ]}),
            "video" => serde_json::json!({"ok": true, "diagnostics": [video()]}),
            "malformed" => {
                return r#"{"secrets":["hook-malformed-secret"],"diagnostics":"nope"}"#.to_string();
            }
            _ => serde_json::json!({"ok": true}),
        }
        .to_string()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_scenario_end(handle: u64, request: *const c_char) -> *mut c_char {
    end_hook("scenario_end", handle, request)
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_file_end(handle: u64, request: *const c_char) -> *mut c_char {
    end_hook("file_end", handle, request)
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_drop_instance(handle: u64) -> *mut c_char {
    guard("envelope", move || {
        // The wait comes first and holds no lock: the instance stays live
        // meanwhile, as a slow plugin's would.
        let (delay, log) = INSTANCES
            .lock()
            .expect("instances")
            .as_ref()
            .and_then(|instances| instances.get(&handle))
            .map_or((0, None), |instance| {
                (
                    instance.drop_delay_ms,
                    instance
                        .end_log
                        .clone()
                        .map(|path| (path, instance.prefix.clone())),
                )
            });
        // After the hooks in the same log, so a test sees the order.
        if let Some((path, prefix)) = log
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            use std::io::Write;
            let _ = writeln!(file, "drop {prefix}");
        }
        std::thread::sleep(std::time::Duration::from_millis(delay));
        let mut guard = INSTANCES.lock().expect("instances");
        if let Some(instance) = guard.get_or_insert_with(HashMap::new).remove(&handle) {
            if let Some(path) = instance.drop_log {
                let _ = std::fs::write(path, "dropped");
            }
        }
        r#"{"ok":true}"#.to_string()
    })
}

/// A string allocated by this crate's allocator must be freed by this crate's
/// allocator. The host calling `free` on it directly is undefined behaviour.
///
/// # Safety
/// `s` must be a pointer this library returned and has not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bddkit_free_string(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
