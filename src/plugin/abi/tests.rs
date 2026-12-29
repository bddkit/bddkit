use super::*;

#[test]
fn a_step_spec_defaults_both_new_flags_to_false() {
    let spec: StepSpec =
        serde_json::from_str(r#"{"pattern":"^x$","group":"g","kind":"action"}"#).unwrap();
    assert!(!spec.wants_vars);
    assert!(!spec.raw_docstring);
}

fn spec_with_args(json: &str, names: &[Option<&str>]) -> StepSpec {
    let mut spec: StepSpec = serde_json::from_str(json).expect("step parses");
    spec.arg_names = names.iter().map(|name| name.map(str::to_string)).collect();
    spec
}

#[test]
fn a_step_with_no_effect_is_unknown_and_one_with_any_effect_is_known() {
    let bare = spec_with_args(r#"{"pattern":"^x$","group":"g","kind":"action"}"#, &[]);
    assert_eq!(bare.effects(&[]), None);
    for key in ["reads", "writes", "sets_vars"] {
        let spec = spec_with_args(
            &format!(r#"{{"pattern":"^x$","group":"g","kind":"action","{key}":[]}}"#),
            &[],
        );
        let effects = spec.effects(&[]).expect("declared, so known");
        assert!(effects.sets_vars.is_empty(), "{key}");
    }
}

#[test]
fn effects_are_filled_from_the_raw_arguments() {
    let spec = spec_with_args(
        r#"{"pattern":"^x$","group":"g","kind":"action","reads":["process:{p}"],
            "writes":["w"],"sets_vars":["fixed","{name}","{name}_*"]}"#,
        &[Some("p"), None, Some("name")],
    );
    let args = |p: &str, name: &str| vec![p.to_string(), "other".to_string(), name.to_string()];
    assert_eq!(
        spec.effects(&args("a", "n")),
        Some(Effects {
            reads: vec!["process:a".to_string()],
            sets_vars: vec!["fixed".to_string(), "n".to_string(), "n_*".to_string()],
        })
    );
    // A value not known statically, wherever it sits, makes the step unknown.
    assert_eq!(spec.effects(&args("<<slot>>", "n")), None);
    assert_eq!(spec.effects(&args("a", "<column>")), None);
    assert_eq!(spec.effects(&args("a", "")), None);
    assert_eq!(spec.effects(&["a".to_string()]), None);

    let writes = spec_with_args(
        r#"{"pattern":"^x$","group":"g","kind":"action","writes":["w:{p}"]}"#,
        &[Some("p")],
    );
    assert!(writes.effects(&["a".to_string()]).is_some());
    assert_eq!(writes.effects(&["<<slot>>".to_string()]), None);
}

#[test]
fn a_manifest_parses() {
    let m: Manifest = serde_json::from_str(
        r#"{"name":"widget","version":"1.2.0","groups":["widget"],"concurrency":"shared"}"#,
    )
    .expect("manifest parses");
    assert_eq!(m.name, "widget");
    assert_eq!(m.groups, vec!["widget".to_string()]);
    assert_eq!(m.concurrency, Concurrency::Shared);
}

#[test]
fn concurrency_defaults_to_shared() {
    // The field enters the ABI now so adding it later cannot break every
    // published plugin; a plugin that omits it means "shared".
    let m: Manifest = serde_json::from_str(r#"{"name":"x","version":"0.1.0","groups":["x"]}"#)
        .expect("manifest parses");
    assert_eq!(m.concurrency, Concurrency::Shared);
}

#[test]
fn a_step_spec_parses_both_kinds() {
    let steps: Vec<StepSpec> = serde_json::from_str(
        r#"[{"pattern":"^a$","group":"widget","kind":"action"},
            {"pattern":"^b$","group":"widget","kind":"assertion"}]"#,
    )
    .expect("steps parse");
    assert!(!steps[0].is_assertion());
    assert!(steps[1].is_assertion());
    assert_eq!(steps[0].group, "widget");
}

#[test]
fn a_step_description_is_optional_in_both_directions() {
    // Plugins published before the field existed must keep loading — they
    // simply list without a description — which is why this is additive
    // and `ABI_VERSION` did not move for it (generation 2 moved once, for #90).
    let plain: Vec<StepSpec> =
        serde_json::from_str(r#"[{"pattern":"^a$","group":"widget","kind":"action"}]"#)
            .expect("steps parse");
    assert!(plain[0].description.is_none());

    let described: Vec<StepSpec> = serde_json::from_str(
        r#"[{"pattern":"^a$","group":"widget","kind":"action","description":"does a"}]"#,
    )
    .expect("steps parse");
    assert_eq!(described[0].description.as_deref(), Some("does a"));
}

#[test]
fn a_dispatch_result_parses_with_defaults() {
    let r: DispatchResult = serde_json::from_str(r#"{"status":"passed"}"#).expect("result parses");
    assert_eq!(r.status, Status::Passed);
    assert!(r.vars.is_empty());
    assert!(r.diagnostics.is_empty());
    assert!(r.error.is_none());
}

#[test]
fn a_malformed_reply_still_yields_the_secrets_it_declared() {
    let reply = r#"{"status":"fatal","secrets":["tok-123456"],"scan":[{"kind":"form","pairs":[["password","p&w%41"]]}],"diagnostics":[{}]}"#;
    assert!(serde_json::from_str::<DispatchResult>(reply).is_err());
    let salvaged = DispatchResult::salvage(reply, "malformed".into()).expect("secrets kept");
    assert_eq!(salvaged.secrets, vec!["tok-123456".to_string()]);
    assert_eq!(salvaged.scan[0].pairs[0].1, "p&w%41");
    assert_eq!(salvaged.status, Status::Fatal);
    assert!(DispatchResult::salvage(r#"{"status":1}"#, "m".into()).is_none());
    // A diagnostic that fits survives its broken neighbour, a `scan`
    // item whose content is not a string is kept as its JSON text, and a
    // diagnostic with a bad `kind` still yields its `http` content.
    let reply = r#"{"status":"fatal","scan":[{"kind":"json","content":{"token":"t-12345678"}}],"diagnostics":[{"kind":"text","title":"ok"},{"kind":5,"content":{"url":"u"}},{}]}"#;
    let salvaged = DispatchResult::salvage(reply, "m".into()).expect("kept");
    assert_eq!(salvaged.diagnostics.len(), 2);
    assert_eq!(salvaged.diagnostics[1].kind, "http");
    assert_eq!(
        salvaged.scan[0].content.as_deref(),
        Some(r#"{"token":"t-12345678"}"#)
    );
    assert!(DispatchResult::salvage("not json", "m".into()).is_none());
}

#[test]
fn an_envelope_carries_the_error() {
    let e: Envelope = serde_json::from_str(r#"{"ok":false,"error":"bucket is required"}"#)
        .expect("envelope parses");
    assert_eq!(e.into_result().unwrap_err(), "bucket is required");
}

#[test]
fn an_envelope_without_a_message_still_fails() {
    // A plugin that returns ok:false with no message must not be reported
    // as a success, and must not panic the host either.
    let e: Envelope = serde_json::from_str(r#"{"ok":false}"#).expect("envelope parses");
    assert!(e.into_result().is_err());
}

#[test]
fn an_init_response_yields_a_handle() {
    let r: InitResponse =
        serde_json::from_str(r#"{"ok":true,"handle":7}"#).expect("init response parses");
    assert_eq!(r.into_result().expect("ok"), 7);
}

#[test]
fn an_init_response_ok_with_no_handle_is_an_error() {
    // A plugin that forgets `handle` must fail loudly at init, not hand
    // back handle 0 and let a later step fail confusingly instead.
    let r: InitResponse = serde_json::from_str(r#"{"ok":true}"#).expect("init response parses");
    let err = r.into_result().unwrap_err();
    assert!(err.error.contains("handle"), "{err:?}");
}

#[test]
fn a_dispatch_request_serialises_the_documented_keys() {
    // These key names are the half of the contract plugin authors parse:
    // renaming one is a breaking change no deserialise-side test would catch.
    let args = vec!["report.pdf".to_string()];
    let request = DispatchRequest {
        instance: "primary",
        args: &args,
        docstring: None,
        table: None,
        artifacts_dir: "/tmp/run/0007".into(),
        workspace_dir: "/tmp/run/workspace/000000".into(),
        debug: false,
        options: OptionsJson::from(&crate::options::Options::default()),
        evidence: true,
        context_evidence: true,
        vars: BTreeMap::new(),
        attempt: 1,
        source_dir: "/suite".into(),
    };
    let value = serde_json::to_value(&request).expect("serialises");
    // `serde_json::Value::Object` is a `BTreeMap` (no `preserve_order`
    // feature here), so keys come back alphabetical, not in field order —
    // sort both sides to pin the key SET without depending on that.
    let mut keys: Vec<&String> = value.as_object().expect("an object").keys().collect();
    keys.sort();
    let mut expected = [
        "instance",
        "args",
        "docstring",
        "table",
        "artifacts_dir",
        "workspace_dir",
        "debug",
        "options",
        "attempt",
        "source_dir",
        "evidence",
        "context_evidence",
        "vars",
    ];
    expected.sort_unstable();
    assert_eq!(keys, expected);
    assert!(
        value["docstring"].is_null(),
        "an absent docstring stays present as null, as the documented payload shows"
    );
    assert_eq!(value["options"]["polling"]["interval_ms"], 100);
    assert_eq!(value["evidence"], true);
}

#[test]
fn the_evidence_additions_are_optional_in_what_a_plugin_sends() {
    let step: StepSpec = serde_json::from_str(
        r#"{"pattern":"^a \"(.*)\" \"(.*)\"$","group":"w","kind":"action","secret_groups":[2]}"#,
    )
    .expect("step parses");
    assert_eq!(step.secret_groups, vec![2]);
    let plain: StepSpec =
        serde_json::from_str(r#"{"pattern":"^a$","group":"w","kind":"action"}"#).unwrap();
    assert!(plain.secret_groups.is_empty());

    let reply: DispatchResult = serde_json::from_str(
        r#"{"status":"fatal","secrets":["s3cr3t-value"],
            "diagnostics":[{"title":"t","kind":"image","path":"a.bin","media_type":"image/png"}]}"#,
    )
    .expect("reply parses");
    assert_eq!(reply.secrets, vec!["s3cr3t-value".to_string()]);
    assert_eq!(
        reply.diagnostics[0].media_type.as_deref(),
        Some("image/png")
    );
    let bare: DispatchResult = serde_json::from_str(r#"{"status":"passed"}"#).unwrap();
    assert!(bare.secrets.is_empty());
}

#[test]
fn an_init_request_serialises_the_documented_keys_and_config_verbatim() {
    let config = serde_json::json!({"bucket": "acme-uploads", "region": "eu-west-1"});
    let request = InitRequest {
        group: "widget",
        instance: "primary",
        config: &config,
        options: OptionsJson::from(&crate::options::Options::default()),
        concurrency: 4,
    };
    let value = serde_json::to_value(&request).expect("serialises");
    let mut keys: Vec<&String> = value.as_object().expect("an object").keys().collect();
    keys.sort();
    let mut expected = ["group", "instance", "config", "options", "concurrency"];
    expected.sort_unstable();
    assert_eq!(keys, expected);
    assert_eq!(value["config"], config);
}

#[test]
fn the_new_manifest_keys_default_to_the_abi_3_model() {
    let plain: Manifest =
        serde_json::from_str(r#"{"name":"w","version":"1","groups":["w"]}"#).expect("parses");
    assert_eq!(plain.handle_scope, HandleScope::Instance);
    assert!(plain.eager_init.is_empty() && plain.deprecated.is_empty());
    let grouped: Manifest = serde_json::from_str(
        r#"{"name":"w","version":"1","groups":["w"],"handle_scope":"group",
            "eager_init":["w"],"deprecated":{"old":"w"}}"#,
    )
    .expect("parses");
    assert_eq!(grouped.handle_scope, HandleScope::Group);
    assert_eq!(grouped.deprecated.get("old").map(String::as_str), Some("w"));
    serde_json::from_str::<Manifest>(
        r#"{"name":"w","version":"1","groups":["w"],"handle_scope":"pool"}"#,
    )
    .expect_err("a scope the host does not know is refused, not degraded");
}

#[test]
fn a_group_init_request_carries_every_instance() {
    let config = serde_json::json!({"dsn": "x"});
    let request = GroupInitRequest {
        group: "db",
        instances: [(
            "main",
            GroupInstance {
                config: &config,
                options: OptionsJson::from(&crate::options::Options::default()),
            },
        )]
        .into(),
        concurrency: 2,
    };
    let value = serde_json::to_value(&request).expect("serialises");
    assert_eq!(value["group"], "db");
    assert_eq!(value["concurrency"], 2);
    assert_eq!(value["instances"]["main"]["config"], config);
    assert!(value["instances"]["main"]["options"].is_object());
}

#[test]
fn an_unknown_field_from_a_newer_plugin_is_ignored() {
    let manifest: Manifest = serde_json::from_str(
        r#"{"name":"widget","version":"1.0.0","groups":["widget"],"capabilities":["streaming"]}"#,
    )
    .expect("a newer plugin's extra keys do not break an older host");
    assert_eq!(manifest.name, "widget");
}

#[test]
fn a_manifest_declares_the_config_fields_of_each_group() {
    // The host prints these and interprets none of them: `fields` is
    // documentation the plugin owns, never a second, weaker copy of the
    // check `validate_config` already enforces.
    let m: Manifest = serde_json::from_str(
        r#"{"name":"s3","version":"1.2.0","groups":["s3"],"fields":{
            "s3":[{"name":"bucket","required":true,
                   "description":"bucket the steps read and write","example":"acceptance"},
                  {"name":"endpoint","description":"S3-compatible endpoint; omit for AWS"}]}}"#,
    )
    .expect("manifest parses");
    let s3 = &m.fields["s3"];
    assert_eq!(s3[0].name, "bucket");
    assert!(s3[0].required);
    assert_eq!(
        s3[0].description.as_deref(),
        Some("bucket the steps read and write")
    );
    assert_eq!(s3[0].example.as_deref(), Some("acceptance"));
    assert_eq!(s3[1].name, "endpoint");
    assert!(!s3[1].required, "required defaults to false");
    assert!(s3[1].example.is_none());
}

#[test]
fn a_manifest_without_fields_parses_to_an_empty_map() {
    // Additive: `ABI_VERSION` did not move for it. A plugin published before
    // the key existed keeps loading and simply describes nothing.
    let m: Manifest = serde_json::from_str(r#"{"name":"x","version":"0.1.0","groups":["x"]}"#)
        .expect("manifest parses");
    assert!(m.fields.is_empty());
}

#[test]
fn a_hook_reply_keeps_what_parses_and_counts_what_does_not() {
    let reply = HookReply::parse(
        r#"{"ok":true,"secrets":["s1",7],"diagnostics":[{"kind":"video","title":"V","url":"https://x.test/v.mp4","started_at_unix_ms":-5},{"title":"no kind"},"nope"]}"#,
    );
    assert!(reply.ok && !reply.malformed);
    assert_eq!(reply.secrets, ["s1"]);
    assert_eq!(reply.diagnostics.len(), 1);
    assert_eq!(
        reply.diagnostics[0].started_at_unix_ms,
        Some(serde_json::json!(-5))
    );
    assert_eq!(reply.unreadable, 2);
}

#[test]
fn a_hook_reply_that_is_no_envelope_still_yields_its_secrets() {
    let reply = HookReply::parse(r#"{"secrets":["kept"],"diagnostics":"nope"}"#);
    assert!(reply.malformed && !reply.ok);
    assert_eq!(reply.secrets, ["kept"]);
    let garbage = HookReply::parse("not json at all");
    assert!(garbage.malformed && garbage.secrets.is_empty());
}
