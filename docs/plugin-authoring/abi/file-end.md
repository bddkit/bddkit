# `bddkit_file_end`

`bddkit_file_end(handle, request)`, with the request and the reply of [`bddkit_scenario_end`](scenario-end.md). Optional. A plugin uses it to hand over what exists only when a feature file is done, such as a recording that a grid finishes writing after the session closes. A plugin closes there whatever it needs closed for that (a browser closes its session) and answers the diagnostics.

The host calls it once for every instance the file used, after the file's last scenario and before [`bddkit_drop_instance`](drop-instance.md), and before the file's `file_finished` event. It does not call it when the file used no step of yours, nor once an interrupt has begun its cleanup. It is never called on the sweeps: not at the end of the run, not on an interrupt, and not for a handle whose first dispatch failed at the boundary. Those paths have no file and no stream to write to. `bddkit_drop_instance` follows as it does today, and still answers an envelope only.

A `shared` plugin (allowed at `concurrency` 1) gets the call for its one run-wide handle at the end of every file, and no drop follows: the handle outlives the call and serves the next file, so a `shared` plugin must not close its session there. Declare `per_worker` when the end of a file ends the instance.

The call blocks the worker until the plugin returns, so the next file on that worker starts later. A plugin that waits for a file should bound the wait and answer.

The reply is read as for `bddkit_scenario_end`, and a diagnostic becomes a `media` event of the same shape, with no `scenario`. A failure of the hook is a warning on the file, never a failed scenario.

Per feature file: a `shared` plugin that exports it is refused at load when the run has `concurrency` above 1. Declare `per_worker`.
