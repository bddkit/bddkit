# `bddkit_dispatch`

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
  "context_evidence": false,
  "vars": {},
  "instance": "backups",
  "attempt": 1,
  "source_dir": "/home/me/suite/features"
}
```

All twelve keys are always present; `docstring` and `table` are `null` when the step carries neither.

- `args`: the regex capture groups in order, or one value per parameter of an `expression`, already interpolated: `<<variable>>`, `<<unique()>>` and `<<null>>` have been resolved before the payload was built. A plugin never sees raw step text and never sees bddkit's variable syntax.
- `docstring`: the step's doc string, interpolated, or `null`.
- `table`: the step's data table as an array of rows of strings, cells interpolated, or `null`. Row 0 is the header row; bddkit does not strip it, and gherkin guarantees every row has the same length as row 0.
- `artifacts_dir`: a fresh, unique directory path for this one dispatch, `<root>/<six-digit counter>` under the run's artifact root. The root is `<temp dir>/bddkit-<run id>` unless the tester passed `--artifacts-dir` (or set `BDDKIT_ARTIFACTS_DIR`), in which case the evidence you write there is what they archive. Always an absolute path. **The host does not create it.** Call `create_dir_all` before writing, and write nothing if you have nothing to write; most dispatches never touch it.
- `workspace_dir`: the working directory of the feature file this call belongs to, for files the run produces rather than evidence about a failure. Unlike `artifacts_dir`, the host has already created it. It is the same directory for every dispatch in one feature file and a different one in every other file, so a plugin can accept a bare file name from a tester without two files colliding on it. It is shared with the host's own steps, so a file written by one and read by the other needs no path in the feature text. Nothing deletes it: a failed run's files stay inspectable.
- `debug`: true while the scenario is inside `I am in debug mode`. It resets at the scenario boundary.
- `evidence`: true when this step's evidence may be kept: always under `bddkit run --events <path> --evidence` (`all`), for a marked step under `--evidence=marked`, and for every step under `--evidence=failures`, where it is held and written only if the scenario fails (a file the plugin wrote, or the host's copy of one named outside the artifact root, stays on disk either way). A plugin may therefore attach a screenshot or a response that nobody would read otherwise. When it is false, a `passed` reply's diagnostics are dropped, and producing them is wasted work. Sent on every attempt of a polled assertion.
- `context_evidence`: always equal to `evidence`. What matters is that the key is there: the host then writes a [failure context](failure-context.md) diagnostic marked `evidence` into the event stream, so a plugin need not attach costly evidence to every `not_yet` and can give it once, when the step has failed. A host that sends no such key writes none.
- `vars`: the variables visible to a `wants_vars` step (`{}` for any other), taken again on every dispatch (so on each attempt of a polled step), `{name: {"value": string|null, "secret": bool}}`. The nearest definition of a name wins (a macro frame over the frames below it, those over the file's globals); inside an `I include`d scenario only that scenario's own variables are visible. `value` is `null` for a variable holding `<<null>>`. `secret` is true when the name contains a privacy word (by default only `secret`), the value is already in the file's secret set, or the variable was bound from a `{name:secret}` macro parameter, so a plugin can keep it out of what it prints. Under `--reveal` (`privacy.reveal`) it is false for everything. Example: `"vars": {"token": {"value": "abc", "secret": true}, "city": {"value": "Riga", "secret": false}}`.
- `attempt`: 1-based within the current eventual or held assertion: `1` on the first dispatch of a polled step, `2` on the next, and `1` for a step that is not polled.
- `source_dir`: the absolute directory of the file the step is written in, as for `bddkit_validate_step`. Resolve a relative path a tester wrote against it.
- `options`: the polling options resolved for this instance, after the global → instance cascade and after any armed eventual-assertion modifier. Informational only: **the retry loop is the host's**, see [rules.md](../rules.md#passed--not_yet--fatal).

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

- `status` (required): `"passed"`, `"not_yet"` or `"fatal"`. Anything else fails the parse and the step.
- `vars` (optional, default `{}`): string → string, written into the scenario's variables so later steps can read `<<uploaded_etag>>`. **Kept only when `status` is `passed`**; on `not_yet` and `fatal` they are dropped, so an intermediate observation cannot leak into the scenario. Under a held assertion they are kept from the last `passed` reply only.
- `diagnostics` (optional, default `[]`): evidence. The console dump appends the diagnostics of a failing reply, once, after the step's message (never into `error`, so a polled assertion's `attempt` events and its timeout message carry the mismatch text alone), and drops a `passed` reply's; but with `bddkit run --events <path> --evidence` every reply's diagnostics, on any status, become `evidence` events in the stream. `content` and `path` are passed through (text over 16 KiB is written under the artifact root and referenced instead; a `path` is absolute or relative to this dispatch's `artifacts_dir`, and a file outside the artifact root is copied in), and the host adds `size`, and `media_type` unless the diagnostic names one (below).
- `secrets` (optional, default `[]`): strings the host adds to its privacy filter, on every status, because a failing reply is where a value is most likely to be quoted. They are registered before anything else in the reply is read, so `error`, the diagnostics and a `not_yet` message are masked too. The filter's `privacy.min_length` applies as to any value: a shorter one is not added (only position can hide it). Use it for values you know are sensitive and the host cannot recognise, such as a signed URL or an access key you generated.
- `scan` (optional, default `[]`): text the host checks for sensitive field names, on every status; it registers what it finds and prints nothing. An item is `{"kind": "json", "content": "…"}`, or `{"kind": "form" | "query", "pairs": [[name, value], …]}`. A `json` item is tried as JSON whatever its origin, and every string under a sensitive name joins the set. The pairs of a `form` or `query` item are raw, not encoded, so a value holding `&`, `=`, `+` or `%XX` is registered whole; send the text parts of a multipart body as `form`. Use it for what a step set before the request leaves (a body with a `password` field) and for the response after it arrives, whether or not evidence is on. Any other `kind` fails the step with class `plugin`.
- `error` (optional, default `null`): the failure message. See [rules.md](../rules.md#passed--not_yet--fatal).
- `class` (optional): the failure class of a `fatal` or `not_yet` reply: `assertion`, `transport`, `db_connection`, `db_statement`, `input` or `unclassified`. It reaches the JUnit `type` and the stream's class. An unknown value counts as absent, and the host warns once per run naming it. When absent the class is `plugin` on a `fatal` and on an action's `not_yet`, and `assertion` on an assertion's `not_yet`, as for an ABI 3 plugin. A polled assertion that runs out keeps the class of its last attempt, so a service that stayed down ends as `transport`.
- `options_instance` (optional, on a `not_yet`): the instance, of the same group, whose polling options govern this poll. The host reads it from the first `not_yet` of an eventual assertion, before the first wait: it takes that instance's options in place of the selected one's, applies the armed modifier's layer on top again, and keeps the deadline counted from the poll's start. An instance the group does not declare fails the step with class `plugin`. Use it when the step polls on behalf of another instance, as a response assertion does for the API the response came from. A held assertion that passes does not send it, so its interval is the selected instance's.
- `output` (optional): lines the host prints to stderr when it has read the reply, on any status and once per attempt of a polled step. An item is `{"text": "…", "syntax": "json" | "xml" | "html" | null}` or `{"title": "…", "headers": [[name, value], …], "sensitive_headers": ["…"]}`. They are rendered as the debug prints are: `json` is pretty-printed and masked by position and by value, `xml` and `html` are masked by value and then beautified, `null` is masked by value and printed as is; each is highlighted when stderr is a terminal. A `headers` item prints its title and aligned `name : value` lines, `***` for a listed name whatever the length, revealed by `--reveal`. Values the same reply registers are masked in it. It never reaches stdout or a file's dump. An item of neither shape fails the step with class `plugin`.
- `global_vars` (optional, default `{}`): written like `set variable … global`, after `vars`, with the same warning when a file-level variable of the name shadows it. Kept only when `status` is `passed`, under a held assertion from the last such reply only. A name in both `vars` and `global_vars` ends as `global_vars` says.

## Masking

The host filters what you send back. `error` and every diagnostic pass through bddkit's privacy filter before they are printed or written, so a value the tester has marked as secret (a `secret` step parameter, a variable with a privacy word in its name, a sensitive header, a password in the config) appears as `***`, including inside a message that quotes it. A diagnostic whose `kind` is `json` is also masked by name: a string or number under a key with `password`, `secret` or `token` as a word is hidden where it stands, and the value joins the file's set. You still receive the real values in `args`, the docstring and the table; masking never changes what a plugin is given. Mark your own secrets with the reply's `secrets` and `scan`, and a step argument with the step's `secret_groups`.

**The host registers in a fixed order, on every status**: the reply's `secrets`, then its `scan` items, then the sensitive fields of its `json` diagnostics and of its structured `http` diagnostics (below), and only then it reads `error`, `vars` or anything it prints or emits. So a `not_yet` message that quotes a body is masked with what the same reply's `scan` revealed, and a `passed` reply whose diagnostics are dropped still registers.

**Files you write are not filtered.** The host masks text; it cannot read a PNG. A screenshot of a password field ships as it is, and the plugin is responsible for it, since the plugin knows what it drew. The host does not hand you the secret set to filter with, because that would give you values you never produced.

## Diagnostics

A diagnostic is `{"title", "kind", "content", "path", "media_type", "url", "started_at_unix_ms", "resource", "in_dump"}`: `kind` is a required string, `title` is required except for the kinds `http` and `sql`, the rest are optional. `resource` names the instance the diagnostic concerns (absent: the selected one) and is the evidence event's own `resource` field. `in_dump: false` keeps the diagnostic out of the console dump and makes it evidence only. `media_type` is the type of the file at `path` (`image/png`); omit it and the host guesses from the extension, `application/octet-stream` when it has no idea. It is read together with a `path`, and in a hook's reply with a `url`: a diagnostic carrying inline `content` has no file for it to describe. `url` is a link to a file kept elsewhere, and `started_at_unix_ms` says when the recorded media began, by the clock of the machine bddkit runs on. Both are read only from a reply of [`bddkit_scenario_end`](scenario-end.md) or [`bddkit_file_end`](file-end.md), where they feed a `media` event and `url` must be an `http` or `https` string the host passes through and never fetches. In a dispatch reply both are ignored, whatever their value. `kind` is free-form text: `text`, `json`, `http`, `image` and `video` are the conventional values, and an unrecognised one is printed as text rather than failing the parse. The host renders each as `--- <title> (<kind>) ---`, then `content`, then `path`, after the step's message. A string `content` keeps this meaning for every kind, `http` and `sql` included.

## Structured `http` and `sql` diagnostics

For the kinds `http` and `sql`, `content` may instead be a JSON object, in the shapes of `docs/design/events-design.md` 9.3: `http` has `method`, `url`, `request` and `response` (each `{"headers": [[name, value], …], "body": "…"}`), `status` and `duration_us`; `sql` has `sql`, `binds` (`null` for SQL NULL) and `duration_us`. An `http` object also carries `sensitive_headers` (header names whose values are hidden, compared without case) and `request_form` (`form`, `multipart` or `raw`, default `raw`: how the request body is laid out). The host renders both with the renderer the built-in steps use, so the dump text is theirs, and hides values by position so that you never mask anything yourself: the listed headers by name; form and query fields named by `privacy.fields`; JSON fields in every `raw` request body and every response body, whatever the Content-Type. A body is cut to 600 characters in the dump, after masking. An `sql` diagnostic is masked by value only and is never in the dump. As evidence the host emits the built-in's event: `sensitive_headers`, `request_form`, `in_dump` and `resource` are not in `content` (`resource` is the event's field), and a long body goes to the artifact root as `request-body.*` / `response-body.*`. An object that does not fit its shape, or an object under another kind, fails the step with class `plugin` and a message that quotes no value from it, followed by the reply's own `error` if it had one; on a `not_yet` reply that ends polling at once. A reply the host cannot parse at all still has its `secrets`, its `scan` items and every diagnostic that fits registered before its text is quoted in the error.

## `instance`

`instance` is the instance the group's selection names for this step. Under `"handle_scope": "group"` it is the only thing that says which instance a step is for, because the handle serves all of them; the host sends it for every plugin, whatever the scope.
