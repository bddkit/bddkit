# `bddkit_select_instance`

`bddkit_select_instance(handle, request)`, replying with an envelope. Optional, and only called on a group-scoped handle: when `I use "<name>" <group>` (or a deprecated word) runs and the file already holds the group's handle, the host calls it with `{"group": "api", "instance": "secondary"}`. Absent means the plugin needs no notice, because every dispatch carries `instance` anyway. When the file has no handle for the group yet, the host only records the selection and the first dispatch carries `instance`, so a plugin must not rely on this call arriving before the first step. A failing reply fails the step.

The selection returns to the group's default at every scenario boundary and the plugin is not told, so treat `instance` in the dispatch request, not the last notice, as the truth.

The selection is per feature file. A `shared` handle is one for the whole run, so a `shared` plugin that exports this symbol is refused at load when the run has `concurrency` above 1, for the reason `bddkit_reset_scenario` is. Declare `"per_worker"`, or do not export it.
