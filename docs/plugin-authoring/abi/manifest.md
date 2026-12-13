# `bddkit_manifest`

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

- `name` (string, required): must be byte-identical to the `name` in the lock entry that pointed at this file, otherwise the load fails. Every diagnostic uses this name.
- `version` (string, required): a manifest without one is a load failure. The host does not otherwise compare it against anything.
- `groups` (array of strings, required, non-empty): the `resources.<group>` sections this plugin serves. Two loaded plugins may not claim the same group.
- `concurrency` (string, optional, default `"shared"`): see [rules.md](../rules.md#concurrency).
- `handle_scope` (string, optional, default `"instance"`): how many instances of a group one handle serves. `"instance"` is one handle per declared instance. `"group"` is one handle for every instance of one group: one per feature file under `per_worker`, one per run under `shared`, and a plugin with two groups has two handles. Use it when state has to survive `I use "<other>" <group>` (the last HTTP response) or when one handle must hold every connection (a database step may name any connection in its table reference). The value set is closed. It applies to every group the manifest claims. See `bddkit_init_instance` for the request a group-scoped handle gets, and `bddkit_select_instance` for how it learns of a switch.
- `eager_init` (array of group names, optional): groups whose `shared` handle the host initialises at startup, after the config and the plugins load and before `run <id>` is printed, instead of at the first step. A failure is exit 2, so an unreachable resource stops the run before any scenario. A plain `doctor` never does this (`doctor --live` calls `bddkit_probe_config`). Declaring it without `"concurrency": "shared"`, or for a group the manifest does not claim, is refused at load. Only groups the config declares an instance of are initialised.
- `deprecated` (object, optional): former switch-step words, each mapped to the group that replaces it, such as `{"connection": "db"}`. The host generates `I use "<name>" <word>` beside `I use "<name>" <group>`, and it selects an instance of the target group exactly as the group's own step does, in feature files, includes and macro bodies alike. `bddkit doctor` lists every use with its replacement, as a hint that never fails the row; `run` says nothing. The load refuses, with exit 2, a target the plugin does not claim, a word that is a resource group, and a word that is another loaded plugin's deprecated word.
- `fields` (object, optional): what each group's `resources.<group>.<instance>` body accepts, keyed by group because one manifest may claim several. A key naming a group this manifest does not claim fails the load, for the same reason an unclaimed step group does: it would shadow the description of the plugin that owns the group. Describing nothing is allowed, and is what a plugin written before this key existed does. `bddkit resource fields --config <suite>` prints this list for every group a loaded plugin serves.

The list also controls `bddkit resource add <group> <name> --<field> <value>`, the one place the host acts on it rather than printing it. Three consequences follow for whoever writes the manifest. A `--<field>` naming a key this list does not declare is refused before anything is written, so a key `validate_config` accepts but the manifest omits cannot be set by a flag at all, only through `--json`. A group that declares no `fields` behaves the other way: with no list to check against, every `--<field>` is accepted and passed through as a string, and refusing a bad key is left entirely to `bddkit_validate_config`. A key named `config`, `env`, `json` or `no-check` can never be set by a flag, because those four long flags belong to the command itself. Such a key is refused outright with a message naming `--json` as the way to set it, so users of a group that needs one of those names can reach it only that way.

Each entry is `{ "name", "required", "type", "description", "example" }`. `name` is the only required one; `required` defaults to `false`, `type` defaults to `"string"`, and `description` and `example` default to absent.

`type` is one of `"string"`, `"boolean"`, `"number"` or `"nonscalar"`. It says what form the value takes and nothing about which values are acceptable; that stays `bddkit_validate_config`'s sole business. A flag's value is text and the host writes the YAML, so without `type`, `--path_style false` writes the string `'false'`, and a key whose value is a boolean can never be set by a flag: `validate_config` correctly refuses it on every input. Declaring `"type": "boolean"` makes the same flag write `false`. `"number"` takes an integer or a fraction. `"nonscalar"` is a key no flag can express, and a `--<field>` naming one is refused with a message pointing at `--json`, as the host's own `default_headers` is. A name outside those four fails the load, with the field and the accepted names in the message, because reading it as a string would bring back the failure the key exists to prevent.

Write a closed set of choices as a string with readable names, not as a boolean: `url_style: path | virtual-hosted` is clearer than `path_style: true | false` to someone configuring a plugin they did not write. `type` is for the cases where no such naming exists: a genuine flag, and a number.

`type` has no effect on a running suite. A hand-written config is still passed to the plugin verbatim, and `type` says nothing about how the group body is parsed: it is consulted only when `resource add` turns a flag's text into YAML. **`example` is always a string**, including for a key whose value is a boolean or a number: write `"example": "true"`, never `"example": true`. A non-string fails the parse of the whole manifest, and the plugin then does not load at all, with a message about a malformed manifest that does not mention `example`. It is a hint for whoever writes the config, not a value a tool pastes in: the config for that key still takes `true`.

The format is deliberately not JSON Schema: no nesting, no enums, no ranges, no defaults, no validation semantics of any kind. `type` is the one exception, and it is not a rule about the value. It says what form the value takes, because the host writes the YAML and cannot render `false` without knowing whether the key wants a boolean or a string. Enforcement is `bddkit_validate_config`'s job, the boundary this whole document keeps; a second, weaker copy of the rules here could only disagree with the first. Put what the keys cannot express in `description`: that a key has a default, that it needs a scheme, that two keys are mutually exclusive.

Describing a key you do not accept, or accepting one you do not describe, is a bug of exactly the kind the `bddkit_list_steps` index note warns about. If your `validate_config` checks the config against a list of known keys, derive one list from the other or keep them adjacent, so a key added to one cannot be missed in the other.

- `implicit_instance` (object, optional): the config body an instance of a group takes when the suite declares no `resources.<group>` section at all, keyed by group. For a plugin whose every key has a default, this key makes the zero-config case work. Without it, the first step of the group fails with "no instance of the resource group is selected, and no default_<group> is set", and the plugin cannot change that, because the refusal comes before `bddkit_init_instance` is called.

```json
{
  "name": "exec",
  "version": "0.1.0",
  "groups": ["exec"],
  "concurrency": "per_worker",
  "implicit_instance": { "exec": {} }
}
```

For every group listed here whose section is absent from the config, the host synthesizes one instance named `default` from the declared body, with the suite's global `options` cascaded over it exactly as for a declared instance that has no `options` key of its own. The instance then goes where a declared instance goes. It passes through `bddkit_validate_config` at load: a body your own validator refuses fails the load with `plugin "<name>": implicit_instance.<group>: <error>`. It appears in `bddkit doctor` (listed and, under `--live`, probed). It becomes `default_<group>` by the existing rule that a group's only instance is its default. Any declared `resources.<group>` section, **even an empty map**, switches the synthesis off for that group: a suite that names its instances gets exactly the ones it named, and `bddkit resource add <group> <name>` on a group that has only the implicit instance creates the section and, by that rule, retires the implicit one. An explicit `default_<group>` naming a group with no section is still an error, as for any undeclared instance. A key naming a group this manifest does not claim fails the load, as for `fields`.

Unknown keys are ignored, so a newer plugin can add manifest keys without breaking an older host. A plugin declaring `implicit_instance` loads on a host that predates the key, and meets the old refusal.
