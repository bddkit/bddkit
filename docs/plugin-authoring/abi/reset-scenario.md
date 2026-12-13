# `bddkit_reset_scenario`

`bddkit_reset_scenario(handle)`, replying with an envelope. Optional: a plugin with no per-scenario state need not export it, and the host then treats every reset as `ok`.

**A plugin that keeps per-scenario state must declare `per_worker`.** Its instance belongs to one feature file, so the only boundary that resets it is that file's own and no other worker is inside it. A `shared` instance is one per run, so one worker's boundary would reset the instance that every other worker is also using mid-scenario: an assertion whose counter an unrelated file keeps zeroing, or a file with no plugin steps at all failing on another file's reset. A `shared` plugin exporting this symbol is therefore refused at load when the run's `concurrency` is greater than 1: exit 2, naming the plugin, before the first request, and the message names `per_worker` as the remedy. At `concurrency: 1` the pairing is legal, because there is one worker and one scenario boundary. If your plugin needs no per-scenario state at all, leave the symbol out and it runs shared at any concurrency.

Called at the scenario boundary for every instance **the current feature file has used**, before the Background steps of the next scenario. It is never called for an instance only some other file has touched, and not at all in a file that has run no step of yours. This call is the plugin's half of bddkit's state rule: HTTP state and the selected instance reset per scenario, variables do not. Clear anything the previous scenario left behind.

**A failed reset fails that scenario**, exactly as a failing Background step would, because a scenario run against state the plugin could not clear can pass for the wrong reason. Answer `{"ok":false,"error":…}` only when you mean it.
