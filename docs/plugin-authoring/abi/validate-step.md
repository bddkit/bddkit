# `bddkit_validate_step`

`bddkit_validate_step(step_index, request)`, optional: `(u32, *const c_char) -> *mut c_char`. `step_index` is the position in your `list_steps` array, as for dispatch. Unlike every other call it takes no instance handle: it runs before any instance exists, and nothing may be connected.

Request:

```json
{ "args": ["report.pdf", "backups"], "docstring": null, "table": null, "source_dir": "/home/me/suite/features" }
```

All four keys are always present, and `source_dir` is the absolute directory of the file the step is written in: the feature file, the included file, or the macro file for a macro body (a run started with a relative path still gets an absolute one; `..` is collapsed by name, no symlink is resolved). Nothing is interpolated: the captures (one value per parameter of an `expression`), doc string and table are as written in the feature file (after a Scenario Outline's `<column>` placeholders are substituted), `<<variable>>` slots included. A step in a macro body has `table: null`, and its captures may hold the macro's own `<<param>>` slots. Check what can be checked without a value (a script's syntax, a literal that is not a number), and accept anything that holds a slot.

Reply: the same envelope as `bddkit_validate_config`, `{"ok": true}` or `{"ok": false, "error": "…"}`. Write `error` so it reads after the step's file and line. Do not quote a `secret_groups` argument or a `{name:secret}` parameter in it: validation errors are printed without the secret filter.

The host calls it for every plugin step in a feature file, in the body of an `I include`d file and in a macro body, before the first request; every loaded macro body is checked whether or not a scenario calls it. A rejection is exit code 2 naming the file and line (for a macro body, the macro and its definition, reported once when the registry is built), and `bddkit doctor` reports it as a failed `steps` row (exit 1) for a feature file or an include; for a macro body it is the failed `macros` row, and the `steps` stage is then skipped. A plugin that does not export the symbol has every step accepted. A hook that fails (a panic, a malformed reply, a NUL byte in the payload, a NULL return) is an error and never counts as acceptance: the run stops rather than start with a step nobody vetted.
