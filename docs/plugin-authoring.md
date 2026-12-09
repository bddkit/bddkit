# Writing a bddkit plugin

This is the complete contract. A plugin is written against this document, not against bddkit's source — nothing here requires reading the host.

## 1. What a plugin is

A plugin is a shared library (`cdylib`) that bddkit opens with `libloading` (`dlopen`) at startup and calls over a small C ABI. It adds two things to a run: **steps** that testers write in `.feature` files, and a **resource group** — a `resources.<group>` block in the config whose contents the host never interprets, exactly the way `resources.api` and `resources.db` work for the kinds that ship in the binary.

**There is no sandbox, and there will not be one.** A plugin runs inside the bddkit process, on the host's threads, with the host's full privileges: its file access, its network, its environment, its ability to `exit()`. `dlopen` runs the library's initialisers before bddkit has looked at a single byte of it. Installing a plugin is the same trust decision as installing any other binary on the machine, and the host's checks (ABI version, manifest name, group ownership) are consistency checks, not a security boundary.

The host and the plugin exchange **only JSON strings**. Rust has no stable ABI, so there is no shared type between them — the contract is a documented JSON schema plus the C representation of a pointer, and nothing else. That is what makes a plugin in another language possible in principle: everything in section 3 is JSON, and the Rust in this document is one way of producing it.

## 2. The crate shape

```toml
# Cargo.toml
# Its own workspace root on purpose: without this, a parent workspace builds
# the plugin implicitly and `cargo clippy --all-targets` in the parent sees it.
[workspace]

[package]
name = "bddkit-s3"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
serde_json = "1.0"
```

The build produces `libbddkit_s3.so` (Linux), `libbddkit_s3.dylib` (macOS) or `bddkit_s3.dll` (Windows) in `target/<profile>/`. That file's path is what goes into the lock file in section 7.

**`tests/fixtures/echo-plugin/` in the bddkit repository is a complete, working plugin — about 600 lines, every export except `bddkit_select_instance`, the reply shapes of ABI 3 plus `scan`, the panic guard, the NUL handling.** Copy it and replace the body. Two things in it are deliberately bad examples for the host's own tests: its `validate_config` refuses a `password` key by quoting the value back, and `the echo should fail quoting "…"` quotes its argument in an error — each exists to prove the host hides what a careless plugin prints, and neither is a pattern to copy. It is also what the host's own test suite runs against, so it cannot rot: a change to the ABI that the fixture does not follow turns the suite red. The group-scoped handle (`handle_scope`, `eager_init`, `deprecated`, `bddkit_select_instance`) is shown by `tests/fixtures/group-plugin/`; the reply keys `class`, `options_instance`, `output` and `global_vars` have no fixture example, so read their entries in `bddkit_dispatch`, and see `bddkit-api` below, which uses all four.

For a plugin that does real work rather than echoing its arguments back, read [`bddkit/bddkit-s3`](https://github.com/bddkit/bddkit-s3): an S3/MinIO plugin with 22 steps, written against this document and nothing else — no part of it required reading the host's source, which is the claim this document opens with. It is where to look for what a skeleton cannot show: validating an instance config the host is blind to, deciding where `not_yet` ends and `fatal` begins, attaching an HTTP exchange to a failure without leaking the credential inside it, and refusing a file name that arrived from a `.feature` file.

Between them, [`bddkit/bddkit-db`](https://github.com/bddkit/bddkit-db) and [`bddkit/bddkit-api`](https://github.com/bddkit/bddkit-api) use every ABI 4 addition, and are where to look for one in use. `db` holds a `shared`, group-scoped handle with `eager_init` and the deprecated word `connection`, and keeps its structured `sql` evidence out of the dump. `api` holds a `per_worker`, group-scoped handle with `bddkit_select_instance`, `bddkit_reset_scenario` and `bddkit_failure_context`. It replies with structured `http` diagnostics, `scan`, `output`, `class`, `options_instance` and `global_vars`. Both declare `expression` steps with their effects, and both send `detail` in their config replies.

## 3. The ABI

`ABI_VERSION` is **5** and the host loads every plugin from `ABI_MIN` **3** up. Every symbol is `extern "C"` and `#[unsafe(no_mangle)]`. Generation 2 added, all optional: the request's `evidence` key, the reply's `secrets`, a diagnostic's `media_type` and a step's `secret_groups`. Generation 3 added, all optional and all described below: the request's `vars` key, a step's `wants_vars` and `raw_docstring`, and the `bddkit_validate_step` export. Generation 4 added, all optional and all described below, in these groups:

- Step specs: `expression` (default: the step declares `pattern` instead), `reads`, `writes` and `sets_vars` (default: absent, the step's effects are unknown).
- Manifest: `handle_scope` (default `"instance"`: one handle per declared instance), `eager_init` (default `[]`: a handle is built at the first step) and `deprecated` (default `{}`: no extra switch words); with them, the `bddkit_select_instance` export (default: no notice of a switch) and the `instances` key of a group-scoped `bddkit_init_instance` request.
- Dispatch request: `instance`, `attempt` and `source_dir`, and `source_dir` in the `bddkit_validate_step` request. A plugin that ignores them is unaffected; the host always sends them.
- Dispatch reply: `scan` (default `[]`), `class` (default: absent, so the class is `plugin` on a `fatal` and an action's `not_yet`, `assertion` on an assertion's `not_yet`), `options_instance` (default: the selected instance's options), `output` (default `[]`) and `global_vars` (default `{}`); in a diagnostic, structured `http` and `sql` content (default: a string `content`), `resource` (default: the selected instance) and `in_dump` (default: in the dump).
- Config replies: the `secrets` (default `[]`) and `detail` (default: none) keys of `bddkit_validate_config` and `bddkit_probe_config`.
- The `bddkit_failure_context` export (default: no context added to a failure).

Generation 5 added one optional step spec key, `negative` (default `false`: the step is not a negative assertion).

**The compatibility rule.** The host loads a plugin reporting a number from `ABI_MIN` (3) to `ABI_VERSION` (5) and refuses one outside that range, newer or older. A compatible change (an optional key or symbol with a default, or a request field an older plugin can ignore) raises only `ABI_VERSION`; an incompatible one (a changed meaning, a new required symbol or key, a new closed value) raises `ABI_MIN` too, and then every published plugin is re-released. The host does not gate an addition on the number you report: a plugin built for 3 does not send the new keys or export the new symbols, and gets each addition's default. Those defaults are the ones named beside each key below (no `instance` use, `class` absent so the class is `plugin`, `handle_scope` `"instance"`, no failure context, and so on). An older host gets no plugin fixes for an older ABI: an ABI 3 host keeps installing the newest ABI 3 release of each plugin through the index, and a user who needs a newer one upgrades the host.

**Moving a plugin to ABI 4** changes two things and nothing else is required: `bddkit_abi_version` returns 4, and the release's `bddkit-plugin.json` says `{"abi": 4, "groups": ["s3"]}` (section 7). The host reads only `abi` from that file; `groups` repeats the manifest's, so the index and the plugin can be checked against each other. Then adopt the additions you need, each on its own.

**Moving a plugin to ABI 5** is the same two changes with the number 5. The host does not tie `negative` to that number: it reads the key from a plugin that reports 3 or 4 too. A host older than ABI 5 ignores the key, and refuses a plugin that reports 5.

| Symbol | Signature | Required |
|---|---|---|
| `bddkit_abi_version` | `() -> u32` | yes |
| `bddkit_manifest` | `() -> *mut c_char` | yes |
| `bddkit_list_steps` | `() -> *mut c_char` | yes |
| `bddkit_validate_config` | `(*const c_char) -> *mut c_char` | yes |
| `bddkit_init_instance` | `(*const c_char) -> *mut c_char` | yes |
| `bddkit_dispatch` | `(u64, u32, *const c_char) -> *mut c_char` | yes |
| `bddkit_drop_instance` | `(u64) -> *mut c_char` | yes |
| `bddkit_reset_scenario` | `(u64) -> *mut c_char` | no |
| `bddkit_probe_config` | `(*const c_char) -> *mut c_char` | no |
| `bddkit_select_instance` | `(u64, *const c_char) -> *mut c_char` | no |
| `bddkit_validate_step` | `(u32, *const c_char) -> *mut c_char` | no |
| `bddkit_failure_context` | `(u64) -> *mut c_char` | no |
| `bddkit_free_string` | `(*mut c_char)` | yes |

Every request the host passes and every reply a plugin returns is a NUL-terminated C string: a request never holds an interior NUL, and the host reads a reply up to its first NUL, as UTF-8 with invalid bytes replaced.

A missing required symbol fails the load with a message naming the symbol. **Returning NULL from any of the string-returning exports is an error**, reported as "plugin `<name>` returned nothing from `<call>`" — there is no reply shape that means "nothing to say"; say it with an envelope.

At load the host does, in order: `dlopen`; call `bddkit_abi_version` and refuse a number outside `ABI_MIN`..=`ABI_VERSION` (3 to 5); resolve every required symbol, then `bddkit_reset_scenario` if it is exported; call `bddkit_manifest`; refuse a manifest whose `name` differs from the lock entry's name, or whose `groups` is empty, or whose `concurrency` is a value outside the closed set of section 6; refuse a manifest that describes the config of a group it does not claim, or declares an `implicit_instance` for one; call `bddkit_list_steps`; refuse any step that declares both or neither of `pattern` and `expression`, whose `expression` does not compile or carries `secret_groups`, whose `group` the manifest does not claim, whose `secret_groups` names a capture group its pattern does not have, that is `negative` and not an assertion, or whose effect names a parameter it does not have; refuse a plugin that declares `shared`, exports `bddkit_reset_scenario`, `bddkit_select_instance` or `bddkit_failure_context`, and meets a run whose `concurrency` is greater than 1 (see that export below); call `bddkit_validate_config` once per instance — every one the config declares, plus the one synthesized from `implicit_instance` for a group the config has no section for — and report every refusal together, not only the first. Then `bddkit_validate_step`, if exported (see that export below). Nothing else is called until a scenario reaches a step.

Three questions can be asked about a `resources.<group>` entry, and each has its own mechanism. Together they state the boundary this document draws: the host knows *that* a group has a config, the plugin knows *what* it means, and only the plugin can find out whether it works.

| Question | Mechanism | Opens a connection |
|---|---|---|
| What keys does this group take? | `fields` in the manifest | no |
| Is this config well-formed? | `bddkit_validate_config` | no |
| Does it actually reach anything? | `bddkit_probe_config` | yes |

### `bddkit_abi_version`

Returns the ABI generation the plugin was built for (3 to 5; build new plugins for 5). This is the one call made before the version is known, so it is an unavoidable act of faith on both sides: export it with exactly this signature.

### `bddkit_manifest`

```json
{
  "name": "s3",
  "version": "1.2.0",
  "groups": ["s3"],
  "concurrency": "shared",
  "fields": {
    "s3": [
      { "name": "bucket",   "required": true,  "description": "bucket the steps read and write", "example": "acceptance" },
      { "name": "endpoint", "required": false, "description": "S3-compatible endpoint; omit for AWS" },
      { "name": "path_style", "type": "boolean", "description": "address the bucket in the path", "example": "true" }
    ]
  }
}
```

- `name` (string, required) — must be byte-identical to the `name` in the lock entry that pointed at this file, otherwise the load fails. It is the name every diagnostic uses.
- `version` (string, required) — required so a manifest without one is a load failure; the host does not otherwise compare it against anything.
- `groups` (array of strings, required, non-empty) — the `resources.<group>` sections this plugin serves. Two loaded plugins may not claim the same group.
- `concurrency` (string, optional, default `"shared"`) — see section 6.
- `handle_scope` (string, optional, default `"instance"`) — how many instances of a group one handle serves. `"instance"` is one handle per declared instance. `"group"` is one handle for every instance of one group: one per feature file under `per_worker`, one per run under `shared`, and a plugin with two groups has two handles. Use it when state has to survive `I use "<other>" <group>` (the last HTTP response) or when one handle must hold every connection (a database step may name any connection in its table reference). The value set is closed. It applies to every group the manifest claims. See `bddkit_init_instance` for the request a group-scoped handle gets, and `bddkit_select_instance` for how it learns of a switch.
- `eager_init` (array of group names, optional) — groups whose `shared` handle the host initialises at startup, after the config and the plugins load and before `run <id>` is printed, instead of at the first step. A failure is exit 2, so an unreachable resource stops the run before any scenario. A plain `doctor` never does this (`doctor --live` calls `bddkit_probe_config`). Declaring it without `"concurrency": "shared"`, or for a group the manifest does not claim, is refused at load. Only groups the config declares an instance of are initialised.
- `deprecated` (object, optional) — former switch-step words, each mapped to the group that replaces it, such as `{"connection": "db"}`. The host generates `I use "<name>" <word>` beside `I use "<name>" <group>`, and it selects an instance of the target group exactly as the group's own step does, in feature files, includes and macro bodies alike. `bddkit doctor` lists every use with its replacement, as a hint that never fails the row; `run` says nothing. Refused at load, exit 2: a target the plugin does not claim, a word that is a resource group and a word that is another loaded plugin's deprecated word.
- `fields` (object, optional) — what each group's `resources.<group>.<instance>` body accepts, keyed by group because one manifest may claim several. A key naming a group this manifest does not claim fails the load, for the same reason an unclaimed step group does: it would shadow the description of whichever plugin legitimately owns it. Describing nothing is fine, and is what a plugin written before this key existed does. This is what `bddkit resource fields --config <suite>` prints, for every group a loaded plugin serves.

It also gates `bddkit resource add <group> <name> --<field> <value>`, which is the one place the host acts on this list rather than printing it, and three consequences follow for whoever writes the manifest. A `--<field>` naming a key this list does not declare is refused before anything is written, so a key `validate_config` accepts but the manifest omits cannot be set by a flag at all — only through `--json`. A group that declares no `fields` is the opposite: with no list to check against, every `--<field>` is accepted and passed through as a string, and refusing a bad key is left entirely to `bddkit_validate_config`. And a key named `config`, `env`, `json` or `no-check` can never be set by a flag, because those four long flags belong to the command itself — such a key is refused outright with a message naming `--json` as the way to set it, so a group that needs one of those names should expect its users to reach it only that way.

Each entry is `{ "name", "required", "type", "description", "example" }`. `name` is the only required one; `required` defaults to `false`, `type` defaults to `"string"`, and `description` and `example` default to absent.

`type` is one of `"string"`, `"boolean"`, `"number"` or `"nonscalar"`, and it says what FORM the value takes — never anything about which values are acceptable, which stays `bddkit_validate_config`'s sole business. It exists because a flag's value is text and the host is the one writing YAML: without it, `--path_style false` writes the string `'false'`, and a key whose value is a boolean can then never be set by a flag at all — `validate_config` refuses it, correctly, on every input. Declaring `"type": "boolean"` makes the same flag write `false`. `"number"` takes an integer or a fraction; `"nonscalar"` is a key no flag can express, and a `--<field>` naming one is refused with a message pointing at `--json`, exactly as the host's own `default_headers` is. A name outside those four fails the load, with the field and the accepted names in the message: silently reading it as a string would put back the very failure the key removes.

A closed set of choices is a string with names worth reading, not a boolean — `url_style: path | virtual-hosted` beats `path_style: true | false` for the same reason a dropdown beats a checkbox in someone else's plugin API. `type` is for the cases where no such naming exists: a genuine flag, and a number.

Nothing about `type` reaches a running suite. A hand-written config is still passed to the plugin verbatim, and `type` says nothing about how the group body is parsed — it is consulted only when `resource add` turns a flag's text into YAML. **`example` is always a string**, including for a key whose value is a boolean or a number — write `"example": "true"`, never `"example": true`. A non-string fails the parse of the whole manifest, and the plugin then does not load at all, with a message about a malformed manifest that does not mention `example`. It is a hint for whoever writes the config, not a value a tool pastes in: the config for that key still takes `true`.

This is deliberately **not** JSON Schema: no nesting, no enums, no ranges, no defaults, no validation semantics of any kind. `type` is the one exception and it is not a rule about the value — it says what form the value takes, because the host is the one writing the YAML and cannot render `false` without knowing whether the key wants a boolean or a string. Enforcement is `bddkit_validate_config`'s job, which is the boundary this whole document keeps — a second, weaker copy of the rules here could only ever disagree with the first. Carry what the keys cannot express in `description`: that a key has a default, that it needs a scheme, that two keys are mutually exclusive.

Describing a key you do not accept, or accepting one you do not describe, is a bug of exactly the kind the `bddkit_list_steps` index note warns about. If your `validate_config` checks the config against a list of known keys, derive one list from the other or keep them adjacent, so a key added to one cannot be missed in the other.

- `implicit_instance` (object, optional) — the config body an instance of a group takes when the suite declares **no** `resources.<group>` section at all, keyed by group. For a plugin whose every key has a default this is what makes the zero-config case work: without it the first step of the group fails with "no instance of the resource group is selected, and no default_<group> is set", and nothing the plugin does can change that, because the refusal comes before `bddkit_init_instance` is ever called.

```json
{
  "name": "exec",
  "version": "0.1.0",
  "groups": ["exec"],
  "concurrency": "per_worker",
  "implicit_instance": { "exec": {} }
}
```

For every group listed here whose section is absent from the config, the host synthesizes one instance named `default` from the declared body, with the suite's global `options` cascaded over it exactly as for a declared instance that has no `options` key of its own. It then goes where a declared instance goes: through `bddkit_validate_config` at load — a body your own validator refuses fails the load with `plugin "<name>": implicit_instance.<group>: <error>`, which is the right time to find out — into `bddkit doctor` (listed and, under `--live`, probed), and it becomes `default_<group>` by the existing rule that a group's only instance is its default. Any declared `resources.<group>` section, **even an empty map**, switches the synthesis off for that group: a suite that names its instances gets exactly the ones it named, and `bddkit resource add <group> <name>` on a group that has only the implicit instance creates the section and, by that rule, retires the implicit one. An explicit `default_<group>` naming a group with no section is still an error, as for any undeclared instance. A key naming a group this manifest does not claim fails the load, as for `fields`.

Unknown keys are ignored, so a newer plugin can add manifest keys without breaking an older host — a plugin declaring `implicit_instance` loads on a host that predates the key, and simply meets the old refusal.

### `bddkit_list_steps`

An **array** at the top level:

```json
[
  { "pattern": "^I upload file \"(?P<file>[^\"]+)\" to \"(?P<bucket>[^\"]+)\"$", "group": "s3", "kind": "action",
    "description": "uploads a local file to the bucket this instance is configured for" },
  { "pattern": "^the bucket should contain \"(?P<key>[^\"]+)\"$", "group": "s3", "kind": "assertion",
    "description": "asserts an object with this key exists in the bucket" }
]
```

- `pattern` (string) — a Rust `regex` crate pattern. Anchor it with `^…$`. Each capture group becomes one positional argument at dispatch, in order. A step declares `pattern` or `expression`, exactly one of the two.
- `expression` (string) — a Cucumber expression with bddkit's `{name:type}`, compiled by the same parser as a built-in step, so the step gets what a built-in gets: `I ship {count:uint} to {city}`. The types are `text` (the default, written in quotes), `secret` (`text` whose literal is written `***` in every step text shown and whose value joins the secret set), `any`, and the typed `uint`, `int`, `float`, `word` and `method`, which take a literal of the type or a whole `<<slot>>`, with or without quotes. A wrong literal stops the run before the first request and names the parameter; a slot holding a wrong value fails the step as an `input` failure, and your plugin is not called. `args` holds one value per parameter, in declaration order, quotes removed, whichever form the step was written in. An optional part `(text)` cannot hold a parameter, so declare two steps instead. `bddkit steps list` prints the expression's template (`I ship <count> to "<city>"`).
- `group` (string, required) — must be one the manifest claims.
- `kind` (string, required) — `"action"` or `"assertion"`. Only an assertion may answer `not_yet`, and only an assertion consumes an armed eventual-assertion modifier.
- `negative` (boolean, optional, default `false`) — set it on an assertion that passes when something is absent or does not match: `the bucket should not contain "<key>"`. An assertion that checks a value is not negative, whatever its wording: `status should be 404` is not. The mark changes nothing in how the step runs; `bddkit steps list` shows `assertion, negative` for it (`"negative": true` under `--json`), so that a reader can tell a scenario which only asserts absence. `negative: true` on an `action` fails the load, naming the plugin and the step. Under `--json` each row also carries `sets_vars` as declared, with `{name}` unfilled: `null` for a step that declares no effects, for every builtin and for the host's `I use` row, `[]` for a step that declares only `reads` or `writes`.
- `description` (string, optional) — one line stating the step's effect, shown by `bddkit steps list --config <file> -v`. Localizing it is your job, not the host's: bddkit never translates a plugin's text. Omit it and the step lists without a description.
- `secret_groups` (array of integers, optional, default `[]`) — the capture groups of `pattern` that hold a secret, **counted from 1 like the regex groups themselves**: `[2]` is the second `(…)`, which arrives as `args[1]`. The host treats such a group as it treats a `{name:secret}` parameter of a built-in step: a literal in it is written `***` in the step text the console, the reports and the stream show (a value that came through a `<<variable>>` is left as written), its value is registered with the privacy filter, and its slot is `***` in `step_started.vars`. A number no group has is refused at load, since it would protect nothing. The groups are unnamed, so this is the only way to say it. It applies to `pattern` steps; on an `expression` step it is refused at load, because `{name:secret}` says it there.
- `wants_vars` (boolean, optional, default `false`) — the step reads the file's variables: the dispatch request carries `vars` for it (see `bddkit_dispatch`) and for no other step, so a plugin neither receives values it never asked for nor makes the host serialize them.
- `raw_docstring` (boolean, optional, default `false`) — the host does **not** interpolate this step's doc string: it arrives exactly as written, so a literal `<<` is just text. It exists for steps whose doc string is code (a script): a value spliced into code can change what the code means, so such a step reads values through `vars` instead. `args` and `table` cells are still interpolated. The doc string reaches the plugin dedented but with the leading newline and the trailing newline gherkin keeps, in the interpolated and the raw case alike; count the leading newline when you map a line of the script back to a line of the feature file.
- `reads`, `writes` (arrays of strings, optional) — the state the step uses and leaves behind, in your plugin's own vocabulary, scoped to the plugin: `response`, `page`, `process:{name}`. `reads` feeds `bddkit doctor`'s include hints; `writes` feeds no hint today and only makes the step known. Neither changes anything in a run.
- `sets_vars` (array of strings, optional) — the variables the step writes: `{name}` (the raw value of parameter `name`), a fixed name, or a trailing `*` for a family (`last_insert_*`, `{prefix}_*`). A family matches an `@exports` name by prefix and is never reported.

**Step effects** are those three keys. A `{param}` in any of them is filled with the parameter's raw text, or for a `pattern` step with a named capture group's; a name the step does not have, a secret one (`doctor` prints what it holds), or any group of a `pattern` with `secret_groups` (a group can nest inside a secret one, so declare such a step as an `expression`) is refused at load. A step that declares none of the three is unknown, and so is one where a placeholder's value holds a `<<slot>>` or an Outline `<column>`. A step that declares any of them is known and sets exactly what `sets_vars` lists, so a step that writes nothing and uses no state says `"sets_vars": []`. `doctor` reads them for two hints, shown under its `steps` row and never failing it:

- A step right after an `I include` that `reads` some state and `sets_vars` a variable the helper does not export gets `extract "<name>" reads the <state> the include left behind; export the value from the helper instead`. A reader that sets nothing gets no hint, and a family gets none, having no one name to export.
- An `@exports` name no step of the helper writes is reported, with `sets_vars` standing in for what a plugin step writes. An unknown step makes `doctor` give up on the helper: it reports nothing rather than guess.

**Name your capture groups in a `pattern`.** `bddkit steps list` renders a pattern as a template by replacing each group with its name, so `(?P<bucket>[^"]+)` reads as `<bucket>` while a bare `([^"]+)` degrades to `<value1>`. Named groups stay addressable by index, so nothing about dispatch changes.

**The index of a step in this array is its identity.** It is the `u32` the host passes to `bddkit_dispatch`, so the array's order is part of your plugin's internal contract with itself — dispatch on the index, and keep the `match` arms and the array in one place so they cannot drift.

The `regex` crate has no backtracking and no lookahead. Patterns are matched against the **raw step text**, before any variable interpolation, so a pattern can never depend on a variable's value.

If your pattern also matches a bddkit built-in step, another plugin's step, or a macro, that step is **ambiguous**: the run stops before the first request with a message listing every definition that matched. It is not "first wins" — nothing is silently shadowed, but nothing works either. Make your patterns specific. An `expression` is checked harder: one that can overlap a built-in step, a macro or another plugin's `expression` stops every run at startup with `conflicts with`, whether or not a scenario uses it, as a macro does.

### `bddkit_validate_step`

`bddkit_validate_step(step_index, request)`, **optional**: `(u32, *const c_char) -> *mut c_char`. `step_index` is the position in your `list_steps` array, as for dispatch. Unlike every other call it takes **no instance handle** — it runs before any instance exists, and nothing may be connected.

Request:

```json
{ "args": ["report.pdf", "backups"], "docstring": null, "table": null, "source_dir": "/home/me/suite/features" }
```

All four keys are always present, and `source_dir` is the absolute directory of the file the step is written in: the feature file, the included file, or the macro file for a macro body (a run started with a relative path still gets an absolute one; `..` is collapsed by name, no symlink is resolved). Nothing is interpolated: the captures (one value per parameter of an `expression`), doc string and table are as written in the feature file (after a Scenario Outline's `<column>` placeholders are substituted), `<<variable>>` slots included. A step in a macro body has `table: null`, and its captures may hold the macro's own `<<param>>` slots. Check what can be checked without one — a script's syntax, a literal that is not a number — and accept anything that holds a slot.

Reply: the same envelope as `bddkit_validate_config`, `{"ok": true}` or `{"ok": false, "error": "…"}`. Write `error` so it reads after the step's file and line. Do not quote a `secret_groups` argument or a `{name:secret}` parameter in it: validation errors are printed without the secret filter.

The host calls it for every plugin step in a feature file, in the body of an `I include`d file and in a macro body, before the first request; every loaded macro body is checked whether or not a scenario calls it. A rejection is exit code 2 naming the file and line (for a macro body, the macro and its definition, reported once when the registry is built), and `bddkit doctor` reports it as a failed `steps` row (exit 1) for a feature file or an include; for a macro body it is the failed `macros` row, and the `steps` stage is then skipped. A plugin that does not export the symbol has every step accepted. A hook that fails — a panic, a malformed reply, a NUL byte in the payload, a NULL return — is an error and never acceptance: the run stops rather than start with a step nobody vetted.

### `bddkit_validate_config`

Called once per declared instance at startup, before the first request, with the same request payload as `init_instance`. Nothing is connected yet — this is a schema check, not a reachability check. Rejecting here is what turns a typo in the config into exit code 2 instead of a failure halfway through the suite.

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

Reply — the **envelope**, shared with `drop_instance` and `reset_scenario`:

```json
{ "ok": true }
```

```json
{ "ok": false, "error": "resources.s3.backups requires a string \"bucket\"" }
```

`error` is optional; if it is missing on a failure the host substitutes "the plugin reported a failure with no message" rather than losing the failure. Always send one — the host prefixes it with `resources.<group>.<instance>: `, so write the part after the colon.

Two optional keys, ABI 4, on the reply of both `bddkit_validate_config` and `bddkit_probe_config`; a plugin built for ABI 3 simply has neither:

```json
{ "ok": true, "detail": "https://api.example.com (20s timeout)", "secrets": ["s3cr3t-value"] }
```

`secrets` is a list of values the config holds that must never be printed. The host records them into the process-wide sink before it reads the rest of the reply, on `ok` and on a refusal alike, so the reply's own `error` is masked, and so are the config errors, the `doctor` rows, the block `bddkit resource add` prints when it refuses, and a feature file that never calls a step of this plugin. They obey `privacy.min_length` and `--reveal` like any other secret. A value under a key name the host already treats as secret (`password`, `token`, …) is masked without this; `secrets` is for the values the host cannot recognise by name. Keep each value whole, as the config holds it. A reply that is not valid JSON still has its `secrets` recorded when the JSON parses at all, because the host quotes the malformed reply in its own error.

`detail` is an optional one-line text on an `ok` reply, shown in the instance's `doctor` row and `doctor --json`: from `validate_config` in the static row, from `bddkit_probe_config` in the live row (`bddkit resource add` prints the probe's). Keep it to one line. Absent or empty, the row reads as it did before (`probed clean` live, nothing static). A refused instance shows its `error` instead.

### `bddkit_probe_config`

Optional, and the live counterpart of `validate_config`: the one call that is allowed to open a connection. A plugin that does not export it simply has no live check, and that is reported as **not available** — never as a failure. This is where a probe differs from `bddkit_reset_scenario`, which the host treats as `ok` when it is absent: having no per-scenario state to clear really is success, while a reachability check that never ran has proved nothing.

Request: identical to `validate_config`. Reply: the same envelope, with the optional `secrets` and `detail` described there.

Called by `bddkit doctor --live`, once per declared instance of your groups. A plugin that does not export it gets a `skipped` row saying so, not a failed one.

**Stateless.** There is no handle, no `init_instance` beforehand and no `drop_instance` after: build whatever client you need, answer, and tear it down before you reply. A handle-based probe would make every caller run a three-call lifecycle and own the cleanup on each error path, for a call that happens once and holds nothing.

**Never called during a run.** No scenario probes. This is asked by a person or a script that wants to know whether a configuration reaches anything, so it is allowed to be slow and allowed to need the network — the two things `validate_config` must never be.

The split from `validate_config` is the point of having both. `validate_config` runs eagerly at startup for every declared instance, which is what turns a config typo into exit code 2 before the first request; that only works because it connects to nothing and cannot hang. Do not "strengthen" it into a reachability check. Put the reachability check here.

Say what failed, not which layer failed: an endpoint that does not answer, a bucket that does not exist and credentials the server rejected are three different problems, and the error text is the entire value of this call.

The `echo` fixture is the exception that proves the shape rather than the substance: it has nothing to reach, so its probe just returns whatever `probe_error` holds in the instance config. Copy its structure — the guard, the parse, the envelope — and put your client where its `match` is.

### `bddkit_init_instance`

Called **lazily**: the first time a scenario runs a step of that group with that instance selected. Under `shared` that happens once for the whole run; under `per_worker` it happens once per feature file that reaches such a step, because each file gets its own instance — see section 6. A declared instance nobody uses is validated but never initialised. This is where you open connections, spawn processes, authenticate.

Request: identical to `validate_config`, plus the run's worker count:

```json
{ "group": "widget", "instance": "primary", "config": { }, "options": { }, "concurrency": 8 }
```

Under `"handle_scope": "group"` the request describes the whole group instead, and is sent once per handle:

```json
{
  "group": "db",
  "instances": { "main": { "config": { }, "options": { } }, "audit": { "config": { }, "options": { } } },
  "concurrency": 8
}
```

`instances` holds every declared instance of the group, the implicit one included. To refuse, name the instance that failed so the host can say which one: `{ "ok": false, "instance": "audit", "error": "connection refused" }` is reported as `resources.db.audit: connection refused`. Without `instance` the message names the group.

Reply:

```json
{ "ok": true, "handle": 7 }
```

```json
{ "ok": false, "error": "cannot reach http://minio:9000: connection refused" }
```

`handle` is a `u64` you choose — an index into your own table, never a pointer. `ok: true` with no `handle` is an error. Handle `0` is legal.

**A failed init is not cached.** The step that triggered it fails, and the *next* step of that group tries again — so an expensive initialisation that keeps failing is re-attempted per step, not once per run. Fail fast, and put anything slow-but-optional behind the first dispatch that needs it.

**Every call must return a handle distinct from every other live instance of your plugin.** The host initialises without holding its lock, so two workers can call `init_instance` for the same instance at the same time; the loser's handle is then passed to `bddkit_drop_instance` while the winner's stays in use. A plugin that returns a singleton handle would have its live instance destroyed underneath it by that drop. Under `per_worker` several handles being live at once is not a race but the normal state of a parallel run: every feature file that runs a step of yours holds its own.

### `bddkit_dispatch`

`bddkit_dispatch(handle, step_index, request)`. `step_index` is the position in your `list_steps` array.

Request:

```json
{
  "args": ["report.pdf", "backups"],
  "docstring": null,
  "table": null,
  "artifacts_dir": "/tmp/bddkit-3n2k9a0f1x7q/000007",
  "workspace_dir": "/tmp/bddkit-3n2k9a0f1x7q/workspace/000004",
  "debug": false,
  "options": { "polling": { "timeout_secs": 30, "interval_ms": 100 } },
  "evidence": false,
  "vars": {},
  "instance": "backups",
  "attempt": 1,
  "source_dir": "/home/me/suite/features"
}
```

All twelve keys are always present; `docstring` and `table` are `null` when the step carries neither.

- `args` — the regex capture groups in order, or one value per parameter of an `expression`, **already interpolated**: `<<variable>>`, `<<unique()>>` and `<<null>>` have been resolved before the payload was built. A plugin never sees raw step text and never sees bddkit's variable syntax.
- `docstring` — the step's doc string, interpolated, or `null`.
- `table` — the step's data table as an array of rows of strings, cells interpolated, or `null`. **Row 0 is the header row**; bddkit does not strip it, and gherkin guarantees every row has the same length as row 0.
- `artifacts_dir` — a fresh, unique directory path for this one dispatch, under the run's artifact root, `<root>/<six-digit counter>` — `<temp dir>/bddkit-<run id>` unless the tester passed `--artifacts-dir` (or set `BDDKIT_ARTIFACTS_DIR`), in which case the evidence you write there is what they archive. Always an absolute path. **The host does not create it.** Call `create_dir_all` before writing, and write nothing if you have nothing to write — most dispatches never touch it.
- `workspace_dir` — the working directory of the feature file this call belongs to, for files the run produces rather than evidence about a failure. **The host has already created it**, unlike `artifacts_dir`. It is the same directory for every dispatch in one feature file and a different one in every other file, so a plugin can accept a bare file name from a tester without two files colliding on it. It is shared with the host's own steps, so a file written by one and read by the other needs no path in the feature text. Nothing deletes it: a failed run's files stay inspectable.
- `debug` — true while the scenario is inside `I am in debug mode`. It resets at the scenario boundary.
- `evidence` — true when this step's evidence may be kept: always under `bddkit run --events <path> --evidence` (`all`), for a marked step under `--evidence=marked`, and for every step under `--evidence=failures`, where it is held and written only if the scenario fails (a file the plugin wrote, or the host's copy of one named outside the artifact root, stays on disk either way). So a plugin may attach a screenshot or a response that nobody would read otherwise. When it is false, a `passed` reply's diagnostics are dropped, and producing them is wasted work. Sent on every attempt of a polled assertion.
- `vars` — the variables visible to a `wants_vars` step (`{}` for any other), taken again on every dispatch (so on each attempt of a polled step), `{name: {"value": string|null, "secret": bool}}`. The nearest definition of a name wins (a macro frame over the frames below it, those over the file's globals); inside an `I include`d scenario only that scenario's own variables are visible. `value` is `null` for a variable holding `<<null>>`. `secret` is true when the name contains a privacy word (by default only `secret`), the value is already in the file's secret set, or the variable was bound from a `{name:secret}` macro parameter, so a plugin can keep it out of what it prints. Under `--reveal` (`privacy.reveal`) it is false for everything. Example: `"vars": {"token": {"value": "abc", "secret": true}, "city": {"value": "Riga", "secret": false}}`.
- `attempt` — 1-based within the current eventual assertion: `1` on the first dispatch of a polled step, `2` on the next, and `1` for a step that is not polled.
- `source_dir` — the absolute directory of the file the step is written in, as for `bddkit_validate_step`. Resolve a relative path a tester wrote against it.
- `options` — the polling options resolved for this instance, after the global → instance cascade and after any armed eventual-assertion modifier. Informational: **the retry loop is the host's**, see section 5.

Reply:

```json
{
  "status": "passed",
  "vars": { "uploaded_etag": "d41d8cd9" },
  "diagnostics": [],
  "secrets": [],
  "error": null
}
```

```json
{
  "status": "fatal",
  "error": "403 Forbidden",
  "diagnostics": [
    { "title": "PUT /backups/report.pdf", "kind": "http", "content": "HTTP/1.1 403 Forbidden\n…", "path": null },
    { "title": "Screenshot",              "kind": "image", "content": null, "path": "/tmp/bddkit-3n2k9a0f1x7q/000007/fail.png" }
  ]
}
```

- `status` (required) — `"passed"`, `"not_yet"` or `"fatal"`. Anything else fails the parse and the step.
- `vars` (optional, default `{}`) — string → string, written into the scenario's variables so later steps can read `<<uploaded_etag>>`. **Kept only when `status` is `passed`**; on `not_yet` and `fatal` they are dropped, so an intermediate observation cannot leak into the scenario.
- `diagnostics` (optional, default `[]`) — evidence. The console dump appends the diagnostics of a failing reply, once, after the step's message (never into `error`, so a polled assertion's `attempt` events and its timeout message carry the mismatch text alone), and drops a `passed` reply's; but with `bddkit run --events <path> --evidence` every reply's diagnostics, on any status, become `evidence` events in the stream. `content` and `path` are passed through (text over 16 KiB is written under the artifact root and referenced instead; a `path` is absolute or relative to this dispatch's `artifacts_dir`, and a file outside the artifact root is copied in), and the host adds `size`, and `media_type` unless the diagnostic names one (below).
- `secrets` (optional, default `[]`) — strings the host adds to its privacy filter, **on every status**: a failing reply is where a value is most likely to be quoted. They are registered before anything else in the reply is read, so `error`, the diagnostics and a `not_yet` message are masked too. The filter's `privacy.min_length` applies as to any value: a shorter one is not added (only position can hide it). Use it for what you know is sensitive and the host cannot — a signed URL, an access key you generated.
- `scan` (optional, default `[]`) — text the host checks for sensitive field names, on every status; it registers what it finds and prints nothing. An item is `{"kind": "json", "content": "…"}`, or `{"kind": "form" | "query", "pairs": [[name, value], …]}`. A `json` item is tried as JSON whatever its origin, and every string under a sensitive name joins the set. The pairs of a `form` or `query` item are raw, not encoded, so a value holding `&`, `=`, `+` or `%XX` is registered whole; send the text parts of a multipart body as `form`. Use it for what a step set before the request leaves (a body with a `password` field) and for the response after it arrives, whether or not evidence is on. Any other `kind` fails the step with class `plugin`.
- `error` (optional, default `null`) — the failure message. See section 5.
- `class` (optional) — the failure class of a `fatal` or `not_yet` reply: `assertion`, `transport`, `db_connection`, `db_statement`, `input` or `unclassified`. It reaches the JUnit `type` and the stream's class. An unknown value counts as absent, and the host warns once per run naming it. When absent the class is `plugin` on a `fatal` and on an action's `not_yet`, and `assertion` on an assertion's `not_yet`, as for an ABI 3 plugin. A polled assertion that runs out keeps the class of its last attempt, so a service that stayed down ends as `transport`.
- `options_instance` (optional, on a `not_yet`) — the instance, of the same group, whose polling options govern this poll. The host reads it from the first `not_yet` of an eventual assertion, before the first wait: it takes that instance's options in place of the selected one's, applies the armed modifier's layer on top again, and keeps the deadline counted from the poll's start. An instance the group does not declare fails the step with class `plugin`. Use it when the step polls on behalf of another instance, as a response assertion does for the API the response came from.
- `output` (optional) — lines the host prints to stderr when it has read the reply, on any status and once per attempt of a polled step. An item is `{"text": "…", "syntax": "json" | "xml" | "html" | null}` or `{"title": "…", "headers": [[name, value], …], "sensitive_headers": ["…"]}`. They are rendered as the debug prints are: `json` is pretty-printed and masked by position and by value, `xml` and `html` are masked by value and then beautified, `null` is masked by value and printed as is; each is highlighted when stderr is a terminal. A `headers` item prints its title and aligned `name : value` lines, `***` for a listed name whatever the length, revealed by `--reveal`. Values the same reply registers are masked in it. It never reaches stdout or a file's dump. An item of neither shape fails the step with class `plugin`.
- `global_vars` (optional, default `{}`) — written like `set variable … global`, after `vars`, with the same warning when a file-level variable of the name shadows it. Kept only when `status` is `passed`. A name in both `vars` and `global_vars` ends as `global_vars` says.

**The host filters what you send back.** `error` and every diagnostic pass through bddkit's privacy filter before they are printed or written, so a value the tester has marked as secret (a `secret` step parameter, a variable with a privacy word in its name, a sensitive header, a password in the config) appears as `***` — including inside a message you quote it in. A diagnostic whose `kind` is `json` is also masked by name: a string or number under a key with `password`, `secret` or `token` as a word is hidden where it stands, and the value joins the file's set. You still receive the real values in `args`, the docstring and the table; masking never changes what a plugin is given. Mark your own secrets with the reply's `secrets` and `scan`, and a step argument with the step's `secret_groups`.

**The host registers in a fixed order, on every status:** the reply's `secrets`, then its `scan` items, then the sensitive fields of its `json` diagnostics and of its structured `http` diagnostics (below), and only then it reads `error`, `vars` or anything it prints or emits. So a `not_yet` message that quotes a body is masked with what the same reply's `scan` revealed, and a `passed` reply whose diagnostics are dropped still registers.

**Files you write are not filtered.** The host masks text; it cannot read a PNG. A screenshot of a password field ships as it is, and the plugin owns that — it knows what it drew. The host does not hand you the secret set to filter with: that would put values you never produced into your hands.

A diagnostic is `{"title", "kind", "content", "path", "media_type", "resource", "in_dump"}`: `kind` is a required string, `title` is required except for the kinds `http` and `sql`, the rest are optional. `resource` names the instance the diagnostic concerns (absent: the selected one) and is the evidence event's own `resource` field. `in_dump: false` keeps the diagnostic out of the console dump and makes it evidence only. `media_type` is the type of the file at `path` (`image/png`); omit it and the host guesses from the extension, `application/octet-stream` when it has no idea. It is read only together with a `path`: a diagnostic carrying inline `content` has no file for it to describe. `kind` is free-form text — `text`, `json`, `http` and `image` are the conventional values, and an unrecognised one degrades to "print it as text" rather than failing the parse. The host renders each as `--- <title> (<kind>) ---`, then `content`, then `path`, after the step's message. A string `content` keeps this meaning for every kind, `http` and `sql` included.

#### Structured `http` and `sql` diagnostics

For the kinds `http` and `sql`, `content` may instead be a JSON object, in the shapes of `docs/events-design.md` 9.3: `http` has `method`, `url`, `request` and `response` (each `{"headers": [[name, value], …], "body": "…"}`), `status` and `duration_us`; `sql` has `sql`, `binds` (`null` for SQL NULL) and `duration_us`. An `http` object also carries `sensitive_headers` (header names whose values are hidden, compared without case) and `request_form` (`form`, `multipart` or `raw`, default `raw`: how the request body is laid out). The host renders both with the renderer the built-in steps use, so the dump text is theirs, and hides values by position so that you never mask anything yourself: the listed headers by name; form and query fields named by `privacy.fields`; JSON fields in every `raw` request body and every response body, whatever the Content-Type. A body is cut to 600 characters in the dump, after masking. An `sql` diagnostic is masked by value only and is never in the dump. As evidence the host emits the built-in's event: `sensitive_headers`, `request_form`, `in_dump` and `resource` are not in `content` (`resource` is the event's field), and a long body goes to the artifact root as `request-body.*` / `response-body.*`. An object that does not fit its shape, or an object under another kind, fails the step with class `plugin` and a message that quotes no value from it, followed by the reply's own `error` if it had one; on a `not_yet` reply that ends polling at once. A reply the host cannot parse at all still has its `secrets`, its `scan` items and every diagnostic that fits registered before its text is quoted in the error.

`instance` is the instance the group's selection names for this step. Under `"handle_scope": "group"` it is the only thing that says which instance a step is for, because the handle serves all of them; the host sends it for every plugin, whatever the scope.

### `bddkit_select_instance`

`bddkit_select_instance(handle, request)`, replying with an envelope. Optional, and only called on a group-scoped handle: when `I use "<name>" <group>` (or a deprecated word) runs and the file already holds the group's handle, the host calls it with `{"group": "api", "instance": "secondary"}`. Absent means the plugin needs no notice, because every dispatch carries `instance` anyway. When the file has no handle for the group yet, the host only records the selection and the first dispatch carries `instance`, so a plugin must not rely on this call arriving before the first step. A failing reply fails the step.

The selection returns to the group's default at every scenario boundary and the plugin is not told, so treat `instance` in the dispatch request, not the last notice, as the truth.

The selection is per feature file. A `shared` handle is one for the whole run, so a `shared` plugin that exports this symbol is refused at load when the run has `concurrency` above 1, for the reason `bddkit_reset_scenario` is. Declare `"per_worker"`, or do not export it.

### `bddkit_drop_instance`

`bddkit_drop_instance(handle)`, replying with an envelope. **When it is called depends on the mode in section 6:** a `per_worker` instance is dropped when its feature file ends — mid-run, while other files are still working — and a `shared` one after the worker pool has drained. Both happen on **every** exit path, including a failed run, `--fail-fast`, and an interrupted run: a file that panics never reaches its own cleanup, so the host sweeps whatever is still registered at the end of the run instead. One more case is neither, and it is `per_worker` only: a per-file handle whose very first dispatch failed at the boundary — a malformed reply, a NUL byte, no reply at all — is dropped right there, before the step's error is reported, because nothing else holds it yet. A `shared` handle in the same situation is kept and reused, since it is already the run's one instance for that group. Close connections and kill child processes here whichever mode you declare: a plugin's external process must not outlive the run, and under `per_worker` it must not outlive its file. A failure is printed as a warning and does not change the exit code. **Also called when the run is interrupted** (Ctrl-C, or a CI job's cancellation signal): the host stops starting new work and runs this same sweep over every live instance before exiting — a plugin never sees a distinct "interrupted" signal of its own, and must not install one, since the process belongs to the host (see `bddkit`'s own README, "Interrupting a run"). A call may already be in flight on another thread when the sweep starts (a step's `bddkit_dispatch` running in `spawn_blocking`, for instance); the host cannot interrupt that call, so `bddkit_drop_instance` may run concurrently with it. Don't rely on drop happening only after every other call for that handle has returned.

### `bddkit_reset_scenario`

`bddkit_reset_scenario(handle)`, replying with an envelope. Optional — a plugin with no per-scenario state need not export it, and the host then treats every reset as `ok`.

**A plugin that keeps per-scenario state must declare `per_worker`.** Its instance belongs to one feature file, so the only boundary that resets it is that file's own and no other worker is inside it. A `shared` instance is one per run, so one worker's boundary would reset the instance every other worker is also mid-scenario with — an assertion whose counter an unrelated file keeps zeroing, or a file with no plugin steps at all failing on someone else's reset. A `shared` plugin exporting this symbol is therefore refused at load when the run's `concurrency` is greater than 1: exit 2, naming the plugin, before the first request, and the message names `per_worker` as the remedy. At `concurrency: 1` the pairing is legal, because there is one worker and one scenario boundary. If your plugin needs no per-scenario state at all, leave the symbol out and it runs shared at any concurrency.

Called at the scenario boundary for every instance **the current feature file has used**, before the Background steps of the next scenario — never for an instance only some other file has touched, and not at all in a file that has run no step of yours. This is the plugin's half of bddkit's state rule: HTTP state and the selected instance reset per scenario, variables do not. Clear anything the previous scenario left behind.

**A failed reset fails that scenario**, exactly as a failing Background step would — running a scenario against state the plugin could not clear is how a suite goes green for the wrong reason. Answer `{"ok":false,"error":…}` only when you mean it.

### `bddkit_failure_context`

`bddkit_failure_context(handle)`, replying `{"diagnostics": […]}` in the shapes of the dispatch reply (`secrets` and `scan` are read too; structured `http` and `sql` diagnostics included). Optional. It is how a plugin adds to the console dump of ANY failing step of the scenario, including a step that is not its own: an API plugin answers the last exchange, so a failing core assertion still shows what was sent.

When a step fails, the host calls it once for every handle the current scenario has dispatched to, in the order the scenario first used them (a handle an earlier scenario of the file created counts again in a later scenario that uses it, and one it did not use does not), and appends each reply's dump after the failing reply's own diagnostics. No call is made once an interrupt has begun its cleanup. The call comes before the next scenario's `bddkit_reset_scenario`, so the state it reads is the failing scenario's. The failing step is the innermost one: a macro or an include around it makes no second call.

The failing step's own handle is included unless its reply already showed something in the dump, a diagnostic that is not `in_dump: false` and not `sql`; so a replay that sent a request shows it once, and an assertion that sent nothing still shows the context. A reply's values are registered as a dispatch reply's are, and the dump is masked like any other. The reply is dump text, and so part of the failure message the reports quote: it is never an `evidence` event.

A panic the plugin catches itself (an export that unwinds into the host aborts the process, so guard it and answer an envelope), a NULL, a reply that does not parse, one that says `"ok": false` or carries an `error`, or a diagnostic whose shape does not fit adds one line, `failure context of plugin "<name>" unavailable: …`, and never changes the failure's class or the step's own message. The line quotes nothing of a malformed reply or a misfit diagnostic; the plugin's own `error` text is shown, masked. An empty `diagnostics` adds nothing. The host sets no timeout on the call: one that blocks holds the failing file's report until it returns, as a blocking dispatch does.

Per feature file, like `bddkit_reset_scenario`: a `shared` plugin that exports it is refused at load when the run has `concurrency` above 1.

### `bddkit_free_string`

```rust
/// # Safety
/// `s` must be a pointer this library returned and has not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bddkit_free_string(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
```

The host copies every reply and immediately hands the original pointer back to **this** function. It never frees plugin memory itself, and you must not free host memory: the `*const c_char` request pointer belongs to the host and is valid only for the duration of the call.

## 4. Four rules only you can keep

The host cannot check any of these. Each one is undefined behaviour or a corrupted test report when broken.

**Wrap every export in `catch_unwind` — including the argument decoding.** Unwinding across an FFI boundary is undefined behaviour. The subtle half is *where* the guard starts:

```rust
fn guard(kind: &str, body: impl FnOnce() -> String) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(reply) => out(reply),
        Err(_) => out(match kind {
            "dispatch" => r#"{"status":"fatal","error":"the plugin panicked"}"#.to_string(),
            _ => r#"{"ok":false,"error":"the plugin panicked"}"#.to_string(),
        }),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_validate_config(request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let raw = input(request);   // INSIDE the guard, on purpose
        …
    })
}
```

Writing `guard("envelope", input(request), |raw| …)` would evaluate `input(request)` *before* entering the guard, and the export would then be exactly as panic-free as that one helper. The same applies to whatever produces the final string: in the fixture, `out` runs outside the guard and is safe there only because it provably cannot panic — `CString::new` returns a `Result` and the fallback literal has no interior NUL. Anything added to such a helper has to preserve that property.

Guard the trivial exports too. "Every export is guarded" is an invariant a reader can check in one pass; "this one happens to be safe" is a judgement every future edit has to make again.

**Free your own strings in `bddkit_free_string`.** A string allocated by your crate's allocator must be released by your crate's allocator. The host and the plugin can be built with different allocators, different `std` versions, even different compilers; freeing plugin memory with the host allocator is undefined behaviour.

**Never print to stdout.** bddkit composes a whole feature file's output into one string and writes it with a single `print!`, precisely so that parallel workers cannot interleave. A line your plugin prints lands in the middle of another file's failure dump, attributed to the wrong test. Return `diagnostics` instead — they end up inside the dump, attached to the step that produced them.

**stderr** is for tracing while someone is debugging, and the way to reach it is the reply's `output`, not a `write` of your own: bddkit's own debug steps print to stderr precisely because it is outside the per-file dump, and `output` gives you the same print, masked and rendered as theirs, in one write. Return `output` only when the request's `debug` is true, unless the step exists to print. Two workers' blocks may still arrive in either order, so tell your users to set `concurrency: 1` when they turn debugging on. What you write to stderr yourself is neither masked nor kept apart from other workers' lines, and nothing there ends up in the test report.

**`create_dir_all(artifacts_dir)` before writing into it.** The host allocates a fresh unique path per dispatch but does not create the directory, because most dispatches write nothing and a `mkdir` per step for the rare case is waste. `workspace_dir` is the opposite and the exception: the host creates that one before handing it over, because it is one directory per feature file rather than a fresh one per dispatch, and several writers share it. Do not `create_dir_all` it and do not delete it.

## 5. `passed | not_yet | fatal`

- **`passed`** — the step succeeded. `vars` are published; `diagnostics` are not shown on the console, and reach the event stream only under `--evidence`.
- **`fatal`** — the step failed and retrying cannot help. The scenario fails with `error`, and the dump appends the diagnostics.
- **`not_yet`** — *one fresh observation says the condition is not met yet.* Only an assertion may answer this. An action that answers `not_yet` fails the scenario with "a plugin action answered not_yet, which only an assertion may do".

**Never sleep inside a plugin.** `not_yet` means "I looked, just now, and it was not there". The host owns the retry loop, the interval and the timeout — it is what the tester armed with `I expect the next assertion to pass within 30 seconds, checking every 500 milliseconds`, and what the `options.polling` cascade configures. A plugin that sleeps burns the host's budget from inside and makes the timeout mean nothing.

Every attempt is a full `bddkit_dispatch` with a fresh `artifacts_dir`. Re-observe: query again, fetch again, list the bucket again. The first answer may be the saved one, never a cached second.

**Without an armed modifier there is no second attempt**, and `not_yet` is simply a failure. That is deliberate: an assertion is not implicitly eventual, the tester opts in per step.

**Send an `error` with every `not_yet` and every `fatal`.** It is optional in the schema, and the host substitutes "the plugin reported a failure with no message" rather than losing the failure — but that message is what the tester reads when the poll finally times out, so make it say what was observed: `"the bucket holds 2 objects, expected 3"`, not `"failed"`.

## 6. `concurrency`

bddkit runs feature files in parallel — `concurrency: 8` by default — and the manifest's `concurrency` is what the host promises about your handles. It is not a request for a thread count.

- **`shared`** (the default) — one instance serves the whole run, and the host may call that one handle from several workers at the same time. In Rust that usually means a `Mutex` around your instance table and around anything mutable inside an instance.
- **`per_worker`** — the host never calls one handle from two workers at once. **This host keeps that promise by giving you one instance per feature file**, created lazily on that file's first step of yours and dropped when the file ends. That is stricter than the mode demands — a file runs on one worker and its scenarios are sequential — and it may later become one instance per worker, with no ABI change and no manifest change. So do not depend on an instance outliving the file that created it, and do not expect two files to share one: state you accumulate is per file, and several instances are alive at once whenever the run is parallel.

The value set is closed: an unknown `concurrency` string fails the manifest parse. A new scheduling mode arrives with an `ABI_MIN` bump (an incompatible change), not with a tolerant parse, so that a mode the host does not implement can never be silently degraded into one it does.

A plugin that genuinely cannot be shared declares `per_worker` and then runs at any concurrency — it does not need its users to set `concurrency: 1`. That is also the mode for per-scenario state, as `bddkit_reset_scenario` above spells out.

## 7. Installing a plugin

`bddkit plugin install <name>[@<version>]` installs a plugin from the index into your `.bddkit/` chain; `owner/repo[@<version>]` installs one that is not in it, taking its name from the manifest rather than from the argument. No version installs the latest release. The index URL is `$BDDKIT_PLUGIN_REGISTRY` (default the `bddkit/bddkit` registry file) and the GitHub base is `$BDDKIT_GITHUB_URL` (default `https://github.com`) — override either to point at a mirror, a private index, or a GitHub Enterprise instance.

`bddkit plugin update [<name>…]` moves every plugin `install` put there to its newest release built for this bddkit's ABI, or only the names given; a newer release for another ABI is reported (`up to date for ABI 3 to 5 (0.1.0): … targets plugin ABI 6, not 3 to 5`), never installed; `--dry-run` prints what would move without moving it.

**Only releases the host can load are installed.** The plugin ABI is checked against the range the host loads (`ABI_MIN` to `ABI_VERSION`) at load, so a release built for an ABI outside it would be refused on every run. Each release says which ABI it targets in an asset `bddkit-plugin.json`, `{"abi": 5}` (see Publishing a plugin). `install <name>` and `install owner/repo` (when the index lists that repository) take the release listed under the highest ABI inside the host's range in the index's `abi` map (`"5": 0.2.0`); if the map has none they refuse and name the ABIs it does list: only newer ones mean a newer bddkit is needed (`bddkit upgrade`), only older ones mean the plugin is not updated for this bddkit yet. An index entry with no map, an `owner/repo` the index does not list (or an index that cannot be read), and `name@version` read the release's `bddkit-plugin.json` and refuse a mismatch before downloading anything; for the latest release of an unlisted repository the refusal suggests pinning, `owner/repo@<version>`. A release that publishes no such asset is downloaded and checked by the library itself (`bddkit_abi_version`); on a mismatch the new files are removed and the lock and any installed version are left as they were. An incompatible ABI bump (one that raises `ABI_MIN`) therefore means a new plugin release; a compatible one does not. The `abi` map is kept by the `registry-abi.yml` workflow in `bddkit/bddkit`, daily and on demand: it resolves each plugin's latest release, reads its `bddkit-plugin.json`, records the release under that ABI (older ABIs stay) and opens a pull request; a plugin release is installable by name, or as `owner/repo` for a listed repository, within a day, and `name@version` or `owner/repo@version` work at once. A latest release without the asset is not recorded. An entry whose repository has only pre-releases has no latest release: it is checked (manifest ABI and `groups`) through the release its `abi` map names and is never advanced, so a newer candidate needs a hand edit of the index until a stable release exists.

`bddkit plugin remove <name>` unregisters a plugin and deletes the files `install` put there, unless another lock file of the chain (`user` and `user.local` share one library directory), or a `.before-upgrade` backup that `upgrade --rollback` would restore, still points into the same release: that one stays, and `plugin prune` collects it once nothing does. `plugin update` keeps the replaced release under the same rule.

`bddkit plugin show [<name>]` lists every installed plugin, or with a name loads that one and prints its source, path, manifest version, groups, concurrency and step count, plus any lower-precedence file it is shadowed by.

`bddkit plugin list [<query>]` browses the index, filtering case-insensitively on name or description, and marks what is already installed.

**Where it goes.** With no `--layer`, install picks the user layer if its directory already exists, else the shared layer if that one exists instead (a container image shipping `/etc/bddkit/`), else the user layer, creating it — a project layer is never picked automatically, so running `install` inside a suite never drops a binary into the repository tree unasked. `--layer <label>` names one of the six candidate files directly: `shared`, `shared.local`, `user`, `user.local`, `project`, `project.local` — the same labels `doctor` prints; `--layer project` is also how a suite gets its first `.bddkit/` directory. `--bddkit-dir <dir>` (or `$BDDKIT_DIR`) wins over both: every subcommand then reads and writes that one directory alone, and combining it with `--layer` is refused.

A plugin's library file is not written beside its lock entry: it goes into the data directory paired with the chosen layer, at `<data>/plugins/<repo-basename>/<version>/<library file>` — keyed by the repository, not the plugin's own name, because for `owner/repo` the name is known only after the library is loaded, and on Windows a directory holding a mapped DLL cannot be renamed.

Each layer has a lock directory (where `plugins.yaml` lives, and where `bddkit doctor` looks) and a library directory (where `install` unpacks):

| Layer | Lock directory | Library directory |
|---|---|---|
| shared | Linux `/etc/bddkit/`; macOS `/Library/Application Support/bddkit/`; Windows `%ProgramData%\bddkit\` | Linux `/usr/local/lib/bddkit`; macOS `/Library/Application Support/bddkit`; Windows `%ProgramData%\bddkit` |
| user | Linux and macOS `$XDG_CONFIG_HOME/bddkit/`, else `~/.config/bddkit/`; Windows `%LOCALAPPDATA%\bddkit\` | Linux and macOS `$XDG_DATA_HOME/bddkit`, else `~/.local/share/bddkit`; Windows `%LOCALAPPDATA%\bddkit` |
| project, project.local | the nearest `.bddkit/` walking up from `<directory of the --config file>` | `.bddkit/` itself |
| override | the `--bddkit-dir` directory itself | the same directory |

Two repositories with the same basename — `alice/bddkit-exec` and `bob/bddkit-exec` — share `<library directory>/plugins/bddkit-exec/<version>/`, so installing the second at a version the first has overwrites it. Keep one of them per layer, or install the other with `--layer`.

A `project` entry is vendoring: `.bddkit/plugins/` is committed along with the lock file that points into it; `project.local` is the gitignored variant, for a local build that never leaves the machine.

A `plugins.yaml` that `plugin install`, `update` or `remove` writes is tool-managed: it round-trips as a parsed value, so keys the host does not know about survive, but the comments and formatting around them do not — the opposite trade from `resource add`, which splices text precisely to keep both.

The fields `install` writes: `version` and `source` (`owner/repo`, set for an index install too) are read back by `show` and `update`; `sha256` (of the downloaded archive) and `target` (the release triple that was installed) are written and otherwise ignored.

### Writing the lock file by hand

The manual alternative `plugin install` replaces — still valid, and still how a hand-picked build gets in:

```yaml
# .bddkit/plugins.yaml
plugin:
  - name: s3
    path: ./libbddkit_s3.so
```

- `plugin` is a list of `{name, path}`. Both are required; a missing `path` is a parse error naming the file.
- **`name` must equal the manifest's `name`.** A mismatch fails the load with both names in the message — it means the lock file points at the wrong file, and every later diagnostic would name the wrong plugin.
- `path` is absolute, or **relative to the lock file's own directory** — that is `.bddkit/`, not the project root. `./libbddkit_s3.so` in the example above resolves to `.bddkit/libbddkit_s3.so`.
- **`~` is not expanded.** A `~/plugins/libs3.so` reaches `dlopen` verbatim and fails with a confusing "no such file".
- Extra keys are ignored.

The lock file is not a single fixed path — it comes from a chain of `.bddkit/` directories, one per layer, read lowest-precedence-first:

(The directories are in the table under "Where it goes" in §7 above.)

Each layer is read as `plugins.yaml` then `plugins.local.yaml`, so up to six candidate files are checked per run. A later candidate overrides an earlier one **entry by entry, keyed by `name`** — a project lock can pin the version CI uses without losing what a developer has installed globally, and a `plugins.local.yaml` beside a committed `plugins.yaml` can point one entry at a local debug build without editing the committed file. Commit `plugins.yaml`; gitignore `plugins.local.yaml`.

The project layer is anchored to the config file's directory, not the working directory, so `bddkit run --config suites/cfg.yaml` finds the same plugins from anywhere. A missing candidate file means no plugins from that layer, which is the normal case — the shared and user layers are absent on most machines. An unset `$XDG_CONFIG_HOME`/`$HOME` (or their OS equivalents) means no user layer at all.

`--bddkit-dir <dir>` (or `$BDDKIT_DIR`; the flag wins when both are given) replaces the whole chain with exactly that one directory — no shared, user or project layers are read. A directory that does not exist is a startup error naming the path.

This chain is **machine state and does not belong in the committed test config**: the config describes the system under test, a `.so` path describes one machine.

`bddkit doctor [--config cfg.yaml] [--bddkit-dir dir]` folds this into its existing pre-run report rather than printing it separately: a `directories` row per candidate file (which layer, whether it was found) and a `plugin_lock` row per resolved plugin entry (which layer it came from, whether the `.so`/`.dll` it names exists).

Then declare instances in the ordinary config, under the group name:

```yaml
paths: [features/]
resources:
  s3:
    backups:
      bucket: acme-backups
      endpoint: http://minio:9000
      options:
        polling: { timeout_secs: 30, interval_ms: 100 }
    archive:
      bucket: acme-archive
default_s3: backups
```

`options` is the one reserved key inside an instance body; the host takes it out, cascades it over the global `options`, and passes the rest through as `config`. `default_<group>` is inferred when the group declares exactly one instance, must be explicit when it declares several, and a `default_<group>` naming a group the config does not declare is a startup error (it is how `default_s4` for `default_s3` gets caught).

A `resources.<group>` block that declares an instance, with no plugin serving that group, exits 2 with "no installed plugin serves the group". An empty `resources.<group>: {}` needs no plugin: `run` accepts it and `doctor` hints that the key can be removed. A loaded plugin whose group the config never mentions is fine — it is simply never used.

Testers then select an instance with `I use "archive" s3`, which the host builds from the loaded group names. The selection resets to `default_<group>` at every scenario boundary, and macros may call plugin steps like any other step.

### Publishing a plugin

`plugin install` and `plugin update` expect a GitHub Releases page laid out one way, so publish yours to match.

Tag every release `v<semver>` — `v0.1.0`, never `0.1.0` or `v1`. `plugin install <name>` with no `@<version>` follows this release's redirect and reads the tag off the landing URL, so an untagged release is invisible to it.

Attach one asset per target, named `<repo-basename>-v<version>-<target>.tar.gz` — `.zip` instead of `.tar.gz` for `x86_64-pc-windows-msvc` — where `<repo-basename>` is the repository's own name (`bddkit-exec` for `bddkit/bddkit-exec`), not the plugin's manifest name. The five targets, verbatim: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`. Missing a target simply means that host cannot install this release.

The Linux `bddkit` binaries run on glibc 2.34 or newer, and a plugin is loaded into that same process, so a Linux plugin built against a newer glibc fails to load on an older system. Build the two Linux targets with `cargo-zigbuild` and the glibc version in the target, which links against 2.34 whatever runner builds it: `cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.34` (and `aarch64-unknown-linux-gnu.2.34`; the library still lands in `target/<target>/release/`, and the asset name keeps the plain target). `scripts/glibc-floor.sh <library>` in `bddkit/bddkit` fails when a library needs more than 2.34. Alpine (musl) is not a target.

Each archive holds exactly one dynamic library for its target (`lib*.so`, `lib*.dylib`, or `*.dll`) — anything else inside it (a `LICENSE`, a `README`) is ignored, but a second library, or none, is a malformed release `plugin install` refuses.

Attach `<asset>.sha256` beside each archive, in plain `sha256sum` output (`<hex>  <file name>`). It is checked against the download before anything is written, and it comes from the same release as the archive — it guards the download's integrity, not who built it.

Attach `bddkit-plugin.json` to every release, a one-line JSON object naming the plugin ABI the library was built for (`bddkit_abi_version`) and the groups it serves: `{"abi": 5, "groups": ["s3"]}`. Without it `install` has to download the archive to find out. The host reads only `abi`; `groups` must equal the manifest's, and a plugin's own test should check that.

`bddkit-exec`'s release workflow is a working template for all of this.

To be reachable by name rather than only by `owner/repo`, open a pull request adding one entry to `plugin-registry.yaml` in `bddkit/bddkit`, with `name` equal to your manifest's own `name`. An entry may carry `abi: {"3": 0.2.0}`, the newest release per ABI, which saves a request per install; it is kept current by a scheduled job rather than by hand. An entry also lists `groups`, the `resources.<group>` keys the plugin serves (`groups: [s3]`), which is how `bddkit plugin install` with no name, `init` and `upgrade` find the plugins a config needs without loading a library; no group may be listed by two entries, and a test of `bddkit` checks that on every change to the file. A plugin that serves a group only through `implicit_instance` still lists it, so an explicit `resources.<group>:` finds the plugin too.

`bddkit init` offers every plugin in the index as a checklist item with its `description`, so the index description is your plugin's pitch.

## 8. Footguns

**`<<null>>` arrives as a real NUL byte.** bddkit's SQL-NULL sentinel is `"\u{0}__bddkit_null__\u{0}"`. JSON escapes control characters, so the payload the host sends is clean ASCII — but after your `serde_json` parse, that argument is a Rust `String` **containing two literal NUL bytes**. `CString::new(arg)` on it returns `Err(NulError)`. Any string of yours that becomes a `CString` — a reply, a path, an argument to a C library — must handle it. The fixture's `out` shows the pattern: `CString::new(s).unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"NUL in reply\"}").expect("literal"))`. Deciding that `<<null>>` means something in *your* domain is your call; crashing on it is not.

**Your library is never unloaded.** bddkit deliberately leaks the mapping at process exit rather than `dlclose` it, because running a thread-local destructor or an `atexit` handler after the code page is unmapped is a segfault in someone's CI, and the process is exiting anyway. It also runs every plugin call on tokio's blocking-pool threads, which outlive the run. So: your `Drop` impls, thread-locals and `atexit` handlers may never run. Everything that must be released — connections, child processes, temp files — is released in `bddkit_drop_instance`, which *is* always called.

**No group name is reserved.** `api`, `srp` and `db` were resource kinds in the binary once; they are the `bddkit-api` and `bddkit-db` plugins' groups now, and `connection` is `bddkit-db`'s deprecated word.

**A YAML tag inside an instance body does not parse.** `resources.<group>` is captured through a flattened map, and serde's buffering for flattened fields cannot represent a YAML tagged value:

```yaml
resources:
  s3:
    backups:
      key: !Foo bar        # error: untagged and internally tagged enums do not support enum input
```

Anchors and aliases are fine; tags are not. Design your instance config out of plain scalars, sequences and mappings.

**`list_steps` is array-rooted.** It has no place to grow a top-level field — a version marker, a capability list — without the host learning to accept both an array and an object. Everything a step needs goes in the step object, where unknown keys are already ignored.

**There is no SDK crate.** Your `Manifest`, `StepSpec` and `DispatchResult` are a hand-copied mirror of the host's types in `src/plugin/abi.rs`. Nothing makes them agree; this document is the only thing preventing the two from drifting. Two consequences: pin the bddkit version you tested against in your README, and prefer building JSON with `serde_json::json!` over deriving `Serialize` on a struct that only looks like the host's — a typo'd key name is then visible in the source instead of hidden behind a `#[serde(rename)]` you forgot.
