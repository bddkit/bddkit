# `bddkit_validate_config`

Called once per declared instance at startup, before the first request, with the same request payload as `init_instance`. Nothing is connected yet: this is a schema check, and it does not test reachability. A rejection here turns a typo in the config into exit code 2 instead of a failure halfway through the suite.

Request:

```json
{
  "group": "s3",
  "instance": "backups",
  "config": { "bucket": "acme-backups", "endpoint": "http://minio:9000" },
  "options": { "polling": { "timeout_secs": 30, "interval_ms": 100 } }
}
```

All four keys are always present. `config` is the instance's YAML body converted verbatim to JSON, minus the reserved `options` key. The host has no schema for it and never looks inside.

Reply: the envelope, shared with `drop_instance` and `reset_scenario`:

```json
{ "ok": true }
```

```json
{ "ok": false, "error": "resources.s3.backups requires a string \"bucket\"" }
```

`error` is optional; if it is missing on a failure the host substitutes "the plugin reported a failure with no message" rather than losing the failure. Always send one. The host prefixes it with `resources.<group>.<instance>: `, so write the part after the colon.

Two optional keys, ABI 4, on the reply of both `bddkit_validate_config` and `bddkit_probe_config`; a plugin built for ABI 3 has neither:

```json
{ "ok": true, "detail": "https://api.example.com (20s timeout)", "secrets": ["s3cr3t-value"] }
```

`secrets` is a list of values the config holds that must never be printed. The host records them into the process-wide sink before it reads the rest of the reply, on `ok` and on a refusal alike, so the reply's own `error` is masked, and so are the config errors, the `doctor` rows, the block `bddkit resource add` prints when it refuses, and a feature file that never calls a step of this plugin. They obey `privacy.min_length` and `--reveal` like any other secret. A value under a key name the host already treats as secret (`password`, `token`, …) is masked without this; `secrets` is for the values the host cannot recognise by name. Keep each value whole, as the config holds it. A reply that is not valid JSON still has its `secrets` recorded when the JSON parses at all, because the host quotes the malformed reply in its own error.

`detail` is an optional one-line text on an `ok` reply, shown in the instance's `doctor` row and `doctor --json`: from `validate_config` in the static row, from `bddkit_probe_config` in the live row (`bddkit resource add` prints the probe's). Keep it to one line. Absent or empty, the row reads as it did before (`probed clean` live, nothing static). A refused instance shows its `error` instead.
