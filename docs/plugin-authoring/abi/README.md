# The ABI

`ABI_VERSION` is 8, and the host loads every plugin from `ABI_MIN` 3 up. Every symbol is `extern "C"` and `#[unsafe(no_mangle)]`. Generation 2 added, all optional: the request's `evidence` key, the reply's `secrets`, a diagnostic's `media_type` and a step's `secret_groups`. Generation 3 added, all optional and each described on its export's page: the request's `vars` key, a step's `wants_vars` and `raw_docstring`, and the `bddkit_validate_step` export. Generation 4 added the following, all optional and each described on its export's page, in these groups:

- Step specs: `expression` (default: the step declares `pattern` instead), `reads`, `writes` and `sets_vars` (default: absent, the step's effects are unknown).
- Manifest: `handle_scope` (default `"instance"`: one handle per declared instance), `eager_init` (default `[]`: a handle is built at the first step) and `deprecated` (default `{}`: no extra switch words); with them, the `bddkit_select_instance` export (default: no notice of a switch) and the `instances` key of a group-scoped `bddkit_init_instance` request.
- Dispatch request: `instance`, `attempt` and `source_dir`, and `source_dir` in the `bddkit_validate_step` request. A plugin that ignores them is unaffected; the host always sends them.
- Dispatch reply: `scan` (default `[]`), `class` (default: absent, so the class is `plugin` on a `fatal` and an action's `not_yet`, `assertion` on an assertion's `not_yet`), `options_instance` (default: the selected instance's options), `output` (default `[]`) and `global_vars` (default `{}`); in a diagnostic, structured `http` and `sql` content (default: a string `content`), `resource` (default: the selected instance) and `in_dump` (default: in the dump).
- Config replies: the `secrets` (default `[]`) and `detail` (default: none) keys of `bddkit_validate_config` and `bddkit_probe_config`.
- The `bddkit_failure_context` export (default: no context added to a failure).

Generation 5 added one optional step spec key, `negative` (default `false`: the step is not a negative assertion).

Generation 6 added, all optional: the `bddkit_scenario_end` and `bddkit_file_end` exports (default: nothing is called when a scenario or a file ends), a diagnostic's `url` and `started_at_unix_ms` (default: absent), and the diagnostic kind `video`.

Generation 7 added one optional step spec key, `utility` (default `false`: the step is not marked, and the stream's `step_started` carries no `utility`).

Generation 8 added, both optional: the dispatch request's `context_evidence` key and, in a `bddkit_failure_context` reply, a diagnostic's `evidence` (default `false`: the diagnostic is dump text only).

## The compatibility rule

The host loads a plugin reporting a number from `ABI_MIN` (3) to `ABI_VERSION` (8) and refuses one outside that range, newer or older. A compatible change (an optional key or symbol with a default, or a request field an older plugin can ignore) raises only `ABI_VERSION`. An incompatible one (a changed meaning, a new required symbol or key, a new closed value) raises `ABI_MIN` too, and then every published plugin is re-released. The host does not gate an addition on the number you report: a plugin built for 3 does not send the new keys or export the new symbols, and gets each addition's default. Those defaults are the ones named beside each key on the export pages (no `instance` use, `class` absent so the class is `plugin`, `handle_scope` `"instance"`, no failure context, and so on). An older host gets no plugin fixes for an older ABI: an ABI 3 host keeps installing the newest ABI 3 release of each plugin through the index, and a user who needs a newer one upgrades the host.

## Moving a plugin to ABI 4

Two changes are required, and nothing else: `bddkit_abi_version` returns 4, and the release's `bddkit-plugin.json` says `{"abi": 4, "groups": ["s3"]}` ([publishing.md](../publishing.md)). The host reads only `abi` from that file; `groups` repeats the manifest's, so the index and the plugin can be checked against each other. Then adopt the additions you need, each on its own.

## Moving a plugin to ABI 5

The same two changes, with the number 5. The host does not tie `negative` to that number: it also reads the key from a plugin that reports 3 or 4. A host older than ABI 5 ignores the key, and refuses a plugin that reports 5.

## Moving a plugin to ABI 6

The same two changes, with the number 6. The host does not tie the two hooks to that number: it calls `bddkit_scenario_end` and `bddkit_file_end` on any plugin that exports them. A host older than ABI 6 never calls them, and refuses a plugin that reports 6.

## Moving a plugin to ABI 7

The same two changes, with the number 7. The host does not tie `utility` to that number: it also reads the key from a plugin that reports 3 to 6. A host older than ABI 7 ignores the key, and refuses a plugin that reports 7.

## Moving a plugin to ABI 8

The same two changes, with the number 8. The host does not tie the two keys to that number: a plugin that reports 3 to 7 reads `context_evidence` and may mark a context diagnostic. A host older than ABI 8 sends no `context_evidence`, ignores the mark, and refuses a plugin that reports 8, so a plugin that should keep loading on it keeps its old number.

## Exports

| Symbol | Signature | Required |
|---|---|---|
| [`bddkit_abi_version`](abi-version.md) | `() -> u32` | yes |
| [`bddkit_manifest`](manifest.md) | `() -> *mut c_char` | yes |
| [`bddkit_list_steps`](list-steps.md) | `() -> *mut c_char` | yes |
| [`bddkit_validate_config`](validate-config.md) | `(*const c_char) -> *mut c_char` | yes |
| [`bddkit_init_instance`](init-instance.md) | `(*const c_char) -> *mut c_char` | yes |
| [`bddkit_dispatch`](dispatch.md) | `(u64, u32, *const c_char) -> *mut c_char` | yes |
| [`bddkit_drop_instance`](drop-instance.md) | `(u64) -> *mut c_char` | yes |
| [`bddkit_reset_scenario`](reset-scenario.md) | `(u64) -> *mut c_char` | no |
| [`bddkit_probe_config`](probe-config.md) | `(*const c_char) -> *mut c_char` | no |
| [`bddkit_select_instance`](select-instance.md) | `(u64, *const c_char) -> *mut c_char` | no |
| [`bddkit_validate_step`](validate-step.md) | `(u32, *const c_char) -> *mut c_char` | no |
| [`bddkit_failure_context`](failure-context.md) | `(u64) -> *mut c_char` | no |
| [`bddkit_scenario_end`](scenario-end.md) | `(u64, *const c_char) -> *mut c_char` | no |
| [`bddkit_file_end`](file-end.md) | `(u64, *const c_char) -> *mut c_char` | no |
| [`bddkit_free_string`](free-string.md) | `(*mut c_char)` | yes |

Every request the host passes and every reply a plugin returns is a NUL-terminated C string. A request never holds an interior NUL, and the host reads a reply up to its first NUL, as UTF-8 with invalid bytes replaced.

A missing required symbol fails the load with a message naming the symbol. **Returning NULL from any of the string-returning exports is an error**, reported as "plugin `<name>` returned nothing from `<call>`". No reply shape means "nothing to say"; say it with an envelope.

## Load sequence

At load the host does, in order: `dlopen`; call `bddkit_abi_version` and refuse a number outside `ABI_MIN`..=`ABI_VERSION` (3 to 8); resolve every required symbol, then `bddkit_reset_scenario` if it is exported; call `bddkit_manifest`; refuse a manifest whose `name` differs from the lock entry's name, or whose `groups` is empty, or whose `concurrency` is a value outside the closed set in [rules.md](../rules.md#concurrency); refuse a manifest that describes the config of a group it does not claim, or declares an `implicit_instance` for one; call `bddkit_list_steps`; refuse any step that declares both or neither of `pattern` and `expression`, whose `expression` does not compile or carries `secret_groups`, whose `group` the manifest does not claim, whose `secret_groups` names a capture group its pattern does not have, that is `negative` and not an assertion, or whose effect names a parameter it does not have; refuse a plugin that declares `shared`, exports `bddkit_reset_scenario`, `bddkit_select_instance`, `bddkit_failure_context`, `bddkit_scenario_end` or `bddkit_file_end`, and meets a run whose `concurrency` is greater than 1 (see [reset-scenario.md](reset-scenario.md)); call `bddkit_validate_config` once per instance (every one the config declares, plus the one synthesized from `implicit_instance` for a group the config has no section for) and report every refusal together, not only the first. Then it calls `bddkit_validate_step`, if exported (see [validate-step.md](validate-step.md)). Nothing else is called until a scenario reaches a step.

## Questions about a resource config

Three questions can be asked about a `resources.<group>` entry, and each has its own mechanism. Together they define the boundary this document draws: the host knows *that* a group has a config, the plugin knows *what* it means, and only the plugin can find out whether it works.

| Question | Mechanism | Opens a connection |
|---|---|---|
| What keys does this group take? | `fields` in the manifest | no |
| Is this config well-formed? | `bddkit_validate_config` | no |
| Does it actually reach anything? | `bddkit_probe_config` | yes |
