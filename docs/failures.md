# Why a scenario failed

A failed scenario carries a class next to its text, so "a test caught a bug" and "staging was down" can be told apart by a CI rule, a report filter or a count. The class is that of the failure that ended the scenario; a macro or an include passes its inner step's class up unchanged.

| Class | When |
|---|---|
| `assertion` | a check did not hold, including after polling ran out |
| `transport` | connection refused, DNS, TLS, an HTTP timeout |
| `db_connection` | a database connection was lost or could not be acquired mid-run |
| `db_statement` | the database refused a statement: a constraint, a missing column or table, a bad literal |
| `input` | the scenario itself is wrong: an undefined variable, a value that is not of its parameter's type, a malformed step argument, an include that cannot be resolved |
| `plugin` | a plugin answered `fatal`, or did not answer |
| `reset` | a plugin's per-scenario reset failed |
| `panic` | the file panicked: a bug in bddkit |
| `unclassified` | a host fault no class fits: the system clock or entropy could not be read |

The console summary splits the failures when there are any: `files: 12, scenarios: 310, failed: 5 (4 assertion, 1 transport)`. The event stream carries `failure_kind` on `scenario_finished` and `kind` on a failed `step_finished`; the JUnit `<failure>` has it as `type`; the HTML report shows a badge on each failed scenario and a filter by class; the Markdown report puts it on the `failure` marker as `kind`. Cucumber JSON has no field for it. The exit code is `1` for any failed scenario, whatever its class. A polling assertion that never held is `assertion`, and one that kept meeting an unreachable service is `transport`. A database that cannot be reached when the run starts is not a scenario failure at all: the run exits `2` before the first request.
