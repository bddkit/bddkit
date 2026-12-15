# `bddkit_scenario_end`

`bddkit_scenario_end(handle, request)`, replying with an envelope that may also carry `diagnostics` and `secrets`. Optional. A plugin uses it to hand over a media file or a link when a scenario ends, such as a screen recording that exists only once the session is closed. The request is `{"artifacts_dir": "<absolute path>"}`, a fresh directory as the dispatch request's is. The host does not create it.

The host calls it after the last step of every scenario, the last scenario of a file included, and before the scenario's `scenario_finished` event. It is called once for every handle the scenario dispatched to, in the order the scenario first used them. A scenario that used no step of yours, or that was skipped, makes no call. Nothing is called once an interrupt has begun its cleanup.

The reply is read on any `ok`, in the order a dispatch reply is read: `secrets` first, then the diagnostics, then `error`. A hook returns file references only. Each diagnostic needs a `title`, a `kind` and exactly one of `path` and `url`:

- `path` is absolute or relative to the request's `artifacts_dir`. A file outside the artifact root is copied in, as for a dispatch diagnostic.
- `url` is a link the host passes through and never fetches. It must be a string that starts with `http://` or `https://`.
- `started_at_unix_ms` is optional: when the recording began, by the clock of the machine bddkit runs on.
- `media_type` is optional, and guessed from the extension when absent.

A diagnostic with `content`, one of the kinds `http` or `sql`, one with a `url` of another scheme, or one that names both or neither of `path` and `url` is refused on its own: it is not written, and the others in the reply still are. Every file reference becomes a `media` event of the stream ([event-stream.md](../../reports/event-stream.md)), written whenever the run has a stream, with or without `--evidence`. The event carries the number of the scenario.

**A failing hook is a warning, never a failed scenario.** An `ok: false` reply, a reply that is not an envelope, a refused diagnostic and a call that returns nothing each add one line to the file's output, masked as the rest of it is. The line quotes no `url` and nothing of a malformed reply. Unlike a failed [`bddkit_reset_scenario`](reset-scenario.md), which fails the next scenario, a failed hook leaves no state behind that a scenario could run against.

`bddkit_reset_scenario` and `bddkit_drop_instance` are unchanged. The hook does not replace the reset: the reset runs before the next scenario and not after the last.

Per feature file, like `bddkit_reset_scenario`: a `shared` plugin that exports it is refused at load when the run has `concurrency` above 1. Declare `per_worker`.
