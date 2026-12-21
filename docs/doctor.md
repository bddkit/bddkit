# Checking a suite: `bddkit doctor`

`bddkit doctor` checks a suite without running it. It does every check a run makes before its first request, lists every problem it finds, one per row, and does not stop at the first. The checks cover:

- config parse, `${VAR}` expansion and ambiguous `default_*`;
- the plugin lock file and ABI versions;
- macro conflicts and cycles;
- step templates: the folders, conflicts between names, cycles, and the body of every template (a problem in one that a scenario calls is a failed row, in one nobody calls a `!` row);
- the `Examples` rows of every template file, as `run` checks them when the file is run on its own (columns equal to the parameters plus the `@docstring` and `@imports` names, each cell of its parameter's type): a `!` row at the `Examples` line or the row, whether or not a scenario calls the template;
- a `templates` folder that overlaps `paths`;
- undefined steps, and plugin steps a plugin's `validate_step` refuses;
- malformed `@priority`/`@serial`/`@requires` tags, and an unmet `@requires` (a warning, a failure under `fail_on_skip`);
- a `paths` that selects nothing;
- every plugin instance its plugin refuses (a DSN the database driver cannot parse, for example).

An unknown step is explained. A typed parameter that refused its literal says which (`parameter <code> expects uint, got "abc"`); otherwise the closest step templates are offered as `did you mean`. `run` prints the same lines:

```console
$ bddkit doctor --config suite.yaml
config: suite.yaml
APP_ENV: dev

  ✓ config                parsed, ${VAR} expanded, defaults resolved
  ✓ plugin_lock api       user — /home/me/.config/bddkit/plugins/bddkit-api/0.1.0/libbddkit_api.so
  ✓ plugins               45 step(s) over 2 group(s)
  ✓ macros                loaded, no conflict or cycle
  ✗ steps features/auth.feature:12  unknown step: "I frobnicate"
  ✗ steps features/auth.feature:14
      unknown step: "the response status is 200"
        did you mean: the response code is <code>
  ✓ scheduling            4 chain(s)
  ✓ api main              https://api.example.test (20s timeout)
  - api main              live probe skipped

2 problem(s)
static checks only — pass --live to also probe the resources
```

A bare `doctor` opens no socket. It is fast, offline and deterministic, so it works without a network, and an API `base_url` pointing at a closed port is not a finding.

## Live probes

`--live` adds the one class of check a run does not have: whether the resources the config names actually answer. Each declared plugin instance is asked to probe its own resource. The `api` plugin sends one `GET` at the `base_url`, and any status means reachable; the `db` plugin opens a connection; an object store checks its bucket. Every instance is named individually, so one dead DSN says which. A plugin that exports no probe is reported as skipped, never as a failure, because a check that never ran has proved nothing. Every declared plugin instance has a row of its own with its resource group as the stage and the instance as the target (`api main`). Every instance its plugin refuses is reported, not only the first, and a refused instance is not probed.

## Flags and exit codes

`bddkit doctor` flags: `[--config <path>]` (same default as `run`: `$BDDKIT_CONFIG`, else `./bddkit.yaml`/`./bddkit.yml`), `--env` to pick a `.env.<name>` layer, `--env-local-from <dir>` as for `run`, `--live`, `--json`, and `run`'s `--junit`/`--cucumber-json` to check that a report path can be written. Exit codes: `0` no check failed, `1` a check failed. `doctor` never exits `2`, so a script's rule is "0 or fix something" (a warning is neither). A config that cannot be found at all is reported the same way, as a failed `config` row.

## The header and `--json`

The header states which `APP_ENV` layer was selected. That is the first thing to check when a suite passes locally and fails in CI. Since `--config` is optional, the header also states how the config path was chosen: `(--config)`, `(BDDKIT_CONFIG)` or `(found in working directory)`. `--json` emits the same report machine-readably. The config choice is its own `config_source` field (`"flag"` / `"env"` / `"discovered"`, or absent when no config was found at all), not only part of the `config` string. An `env_layers` list next to `app_env` names the `.env` files that were read, in load order. Each check is one object with its `status` (`"ok"`, `"failed"`, `"skipped"` or `"warning"`) and a `probe` flag that separates a resource's static row from its live one.

## Warnings

A row marked `!` (`"warning"` in `--json`) is a hint about a suite that `run` accepts. It does not change the exit code and is not counted as a problem; the summary line counts it separately (`no problems found, 1 warning(s)`). The `macros` stage warns about a macro parameter with no type written directly between quotes (`"{session}"`). It is on the `macros` stage, with the macro file and line, the template, the parameter and the fix (`declare it "{session:text}"`), and it is reported even when the macros conflict. A parameter with a type, `"{session:any}"` included, produces no warning: the author chose.

The `templates` stage warns about a `templates` folder that does not exist, a template body nobody calls that would fail, and a problem in the `Examples` rows of a template file.

## Relation to `run`

`doctor` never fixes what it finds, and every static stage is a function that `run` itself calls. If the two ever disagree about whether a config is valid, that is a bug in `doctor`. One finding is made only by `doctor`: a step of a resource group with nothing declared to run on. Examples are an HTTP step over `resources.api: {}`, a DB step with no `resources.db`, and a step of any plugin whose group was emptied to switch its implicit instance off. `run` accepts that config and fails in the scenario, because a `--tag` may keep the scenario out. `doctor` applies no tag filter, so the failure is certain there, and it is reported as one: once per file and group, at the first step that needs it.
