# Skipping what cannot run: `@requires`

A feature file can say what it needs. `@requires(env:NAME)` needs the variable `NAME`, `@requires(cmd:NAME)` needs the program `NAME` on `PATH`:

```gherkin
@requires(env:B2B_CLIENT_ID) @requires(cmd:openssl)
Feature: B2B payments
```

The tag works on a `Feature:`, a `Rule:`, a `Scenario:` and an `Examples:` block, and a row needs everything its tags and those above it name. `env:` reads what `${VAR}` in the config reads (the process environment, then the `.env` layers, plus `BDDKIT_CONFIG_DIR` and `APP_ENV`), and an empty value counts as not set. `cmd:` looks at the process `PATH`, which the `.env` layers do not change. Everything is checked once, before the first request; an unknown kind, an empty name or a program given as a path is exit `2`.

A row whose requirement is not met is skipped: no step of it runs, Background included. It is not a pass and not a failure, so the exit code stays `0` when nothing failed. The console says `SKIP <path>:<line> › <name>: requires env B2B_CLIENT_ID (not set)`, or one `SKIP <path>: …` line when nothing of the file ran; the summary adds `skipped: N`; JUnit writes `<skipped message="…"/>`; Cucumber JSON marks the steps `skipped` and puts the reason in a `before` hook; the event stream has `scenario_skipped`. Before a run, `bddkit list` marks the same rows and `bddkit doctor` has a `!` line per unmet requirement with the files it skips rows in.

A job that must not pass by skipping, such as CI with a deleted secret, sets `fail_on_skip: true`, `--fail-on-skip` or `BDDKIT_FAIL_ON_SKIP=1`. Then one unmet requirement on a selected row exits `2` before the first request: nothing runs, the report files and the event stream stay empty, and each unmet requirement is one line such as `SKIP requires env B2B_CLIENT_ID (not set)`. A row that the tags or a `:LINE` leave out does not count. Under it the `doctor` line is a failed check (`✗`, exit `1`).

`@requires` on a template (its `Scenario`, `Rule` or `Feature`) or on a scenario that `I include` runs applies to the caller. It is read through templates, includes and macros that call each other, and a call in a `Background` skips every scenario of the file. The caller's tags stay as written. The reason ends with the call, for example `requires env B2B_CLIENT_ID (not set) via "I log in as a buyer", features/orders.feature:7`. Each row is checked on its own, so one row of an Outline can be skipped while the next runs. `doctor` and `fail_on_skip` treat an inherited requirement like a direct one, and `doctor` names the caller's file. A malformed `@requires` tag on a template or an included scenario is exit `2`. This changes `I include`: a file that includes a tagged scenario is now skipped when the requirement is unmet.

Three things to keep in mind. A plugin that connects its instances when the run starts still connects them when every row that uses them is skipped. Variables live for the file, so a skipped scenario also skips what it would have saved for the ones after it. A config key that reads an optional variable has to be written `${B2B_CLIENT_ID:-}`, or the config does not load without it.
