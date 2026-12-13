# `bddkit_init_instance`

Called lazily: the first time a scenario runs a step of that group with that instance selected. Under `shared` that happens once for the whole run. Under `per_worker` it happens once per feature file that reaches such a step, because each file gets its own instance (see [rules.md](../rules.md#concurrency)). A declared instance nobody uses is validated but never initialised. Open connections, spawn processes and authenticate here.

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

`handle` is a `u64` you choose: an index into your own table, never a pointer. `ok: true` with no `handle` is an error. Handle `0` is legal.

## Failed initialisation

**A failed init is not cached.** The step that triggered it fails, and the next step of that group tries again, so an expensive initialisation that keeps failing is re-attempted per step, not once per run. Fail fast, and put anything slow but optional behind the first dispatch that needs it.

## Distinct handles

**Every call must return a handle distinct from every other live instance of your plugin.** The host initialises without holding its lock, so two workers can call `init_instance` for the same instance at the same time; the loser's handle is then passed to `bddkit_drop_instance` while the winner's stays in use. A plugin that returns a singleton handle would have its live instance destroyed by that drop. Under `per_worker`, several live handles at once are not a race; they are the normal state of a parallel run: every feature file that runs a step of yours holds its own.
