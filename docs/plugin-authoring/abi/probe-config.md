# `bddkit_probe_config`

Optional. The live counterpart of `validate_config`, and the one call allowed to open a connection. A plugin that does not export it has no live check, and that is reported as not available, never as a failure. Here a probe differs from `bddkit_reset_scenario`, which the host treats as `ok` when it is absent: having no per-scenario state to clear is a success, while a reachability check that never ran has proved nothing.

Request: identical to `validate_config`. Reply: the same envelope, with the optional `secrets` and `detail` described there.

Called by `bddkit doctor --live`, once per declared instance of your groups. A plugin that does not export it gets a `skipped` row saying so, not a failed one.

## Stateless

There is no handle, no `init_instance` beforehand and no `drop_instance` after: build whatever client you need, answer, and tear it down before you reply. A handle-based probe would make every caller run a three-call lifecycle and own the cleanup on each error path, for a call that happens once and holds nothing.

## Never called during a run

No scenario probes. The caller is a person or a script that wants to know whether a configuration reaches anything, so the probe may be slow and may need the network, two things `validate_config` must never do.

This call is split from `validate_config` for this reason. `validate_config` runs eagerly at startup for every declared instance, which turns a config typo into exit code 2 before the first request. That works only because it connects to nothing and cannot hang. Do not extend it into a reachability check. Put the reachability check here.

Name the failure itself in the error, not the layer it came from: an endpoint that does not answer, a bucket that does not exist and credentials the server rejected are three different problems, and the error text is the whole result of this call.

The `echo` fixture shows the shape of a probe but not a real check: it has nothing to reach, so its probe returns whatever `probe_error` holds in the instance config. Copy its structure (the guard, the parse, the envelope) and put your client where its `match` is.
