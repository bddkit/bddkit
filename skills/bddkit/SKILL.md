---
name: bddkit
description: Use when writing, running, fixing or reading the results of bddkit acceptance tests — Gherkin .feature files run by the bddkit binary against browsers, apps, APIs and the systems behind them, configured by a bddkit.yaml.
---

# bddkit

Runs Gherkin `.feature` files against an HTTP API (built in) and plugin-served groups (databases, browsers, mobile apps, shells, object storage); `bddkit plugin install` installs the plugins a config needs. A suite is `bddkit.yaml` plus features; `${VAR}` comes from the environment or a `.env.local` beside the config:

```yaml
paths: [features/]   # relative to this file's folder
macro_paths: [macros/]
templates: [steps/]   # Gherkin step templates, never also in `paths`
resources:
  api:
    main: { base_url: "http://localhost:8080/" }
  db:
    app: { dsn: "postgres://app:${DB_PASS}@localhost/app" }
```

A git worktree lacks the git-ignored `*.local` `.env` layers. Pass `--env-local-from <root of the main checkout>` (the first line of `git worktree list`) to `run`, `doctor`, `list`, `list-all` or `resource add`, or set `BDDKIT_ENV_LOCAL_FROM`. Run from the worktree root: the config's folder is looked up under that checkout by its path relative to the working directory. The MCP tools below need neither.

## Writing steps

- Never guess a step: `bddkit steps list --json`, or `--filter <text> -v`. Templates and macros are in `steps list --json` (`source` is `template` or `macro`, with `file` and `line`); `--env <name>` picks the folders of that environment. To reuse steps, write a template: [references/templates.md](references/templates.md).
- `<<var>>` is a runtime variable, `<name>` an outline placeholder. In a template file there is no outline expansion: only `<<var>>` works there and `<x>` is text.
- JSON held in a variable: `the JSON node "accounts[currency=eur]" of variable "out" should have [at least|at most] 2 elements`, and `extract "accounts[currency=usd].id" from variable "out" as JSON as "id"` (exactly one node, or `…#` for the count). Path grammar: <https://github.com/bddkit/bddkit-crate-json/blob/v0.2.0/README.md#paths>.
- Each `<<unique()>>` is a new token `u<run_id><n>`; `email`/`slug`/`url` are the same token, so write `user-<<unique()>>@example.com`. Reuse one through `set variable`.
- Dates: `<<now()>>` (RFC 3339, UTC) and `<<today()>>` keep one reading per scenario, `live_…` reads anew at each use, `run_…` is the run's start. Arguments in any order: a shift (`+14d`; `-2h`, `+30m` for `now`), a format (`rfc3339`, `rfc3339_ms`, `date`, `unix`, `unix_ms`, `http`, `time`), an offset (`+03:00`). No named zones, and no `<<variable>>` inside the arguments. Never write today's date as a literal.
- Variables live per file, request state per scenario. Files run in parallel: unique data or `@serial(<name>)`.
- `@variableType(int|float|string|bool|array|object|null)`; there is no `number`, and `doctor` does not check matchers.
- Comments: a `#` block directly above a step is that step's comment. A `#` block followed by a blank line is a section: its first line is the title, the rest its note, and it groups the steps below it until the next section. Put a step's note right above it with no blank line, or a viewer shows it as a section.
- A commented line that starts with a step keyword and matches a loaded step is a disabled step: it never runs. A block directly above it is the reason. Full rules: `docs/steps.md`, "Comments, disabled steps and sections".
- Utility steps prepare or wait and assert nothing about the behaviour under test (`I sleep`, `set variable`, `extract … as …`, `Show …`); `bddkit steps list --json` marks them `utility`. A viewer may fold them away, so never put an assertion in one, and keep the checked behaviour in non-utility steps.
- Asynchronous result: `I expect the next assertion to pass within 10 seconds` before the assertion. Something that must NOT happen: `I expect the next assertion to hold for 5 seconds` before the negative assertion; every green run waits the whole period, and it proves nothing after it. Never arm both for one assertion (exit 2), and never hold an `api` response assertion after a `POST`: each attempt sends the request again.
- Never weaken an assertion to go green.

## Check and run

`bddkit doctor` after every edit: exit 0 clean, 1 findings, no network; `!` rows are warnings, which leave exit 0. `bddkit run [paths] [--tag t] [--tag=~t to exclude]`:

| Exit | Meaning | Do |
|---|---|---|
| 1 | a scenario failed | read its class: `assertion`, `transport`, `db_statement`, `input` |
| 2 | never started (config, unknown step, a database unreachable at start), or a report not written | `bddkit doctor`; if clean, `bddkit doctor --live` names the dead resource |

## Reading results

`bddkit run --events run.ndjson` then `bddkit report run.ndjson -o report.md`. `grep -n '^<!-- bddkit:' report.md` lists every part; the `index` gives each scenario's line range for `sed -n`.

## MCP tools

When MCP tools of a server named `bddkit` are available (`list_suites`, `list_scenarios`, `run`, `get_run`, `get_report`, `get_evidence`, `stop_run`: the local UI's MCP server, `bddkit ui mcp`), prefer them to the CLI for running suites and reading results. Call `list_suites` first.

- `run`: in a client with the MCP Tasks extension it is one call that ends with what `get_run` answers (`tasks/cancel` stops the run). Otherwise it returns a run handle at once, and `get_run` with `wait_seconds` (at most 30) waits for the end, with the run's `position` while it goes. A queued run is reported as an error but exists: do not call `run` again for it.
- A green run: read `checks` of `get_run`, what each finished scenario ran and asserted. A passed scenario with `assertions: 0` checked nothing; absent counts mean none were recorded, not zero.
- A failure: `get_run` lists the failed scenarios, `get_report` gives the report. When it is too long, it comes as its index: ask for one `scenario`, or `detail: "steps"` (one line per step, no evidence bodies), then `get_evidence(run_id, scenario, step?, kind?)` for what a step recorded, and `get_artifact` for a file an evidence part names in `path`.

The handle is `<project id>.<run id>`: pass it unchanged to `get_run`, `get_report`, `get_evidence`, `stop_run` and `get_artifact`, which need no `project` (a bare run id is refused). `list_suites`, `list_scenarios`, `run`, `check_suite`, `list_steps` and `list_runs` take an optional `project`: an id from `list_projects`, the absolute path of a registered project, or that of a git worktree of one. With several projects and none given they return an error that lists them. In a git worktree, pass its folder as `project` to every one of these, even with one project: without it they use the registered project's files, usually the main checkout's. The server finds the main checkout's `*.local` `.env` layers itself (a config folder with its own layers keeps them).

The CLI stays the way for everything else: `bddkit doctor`, `bddkit steps list`, and any run when those tools are absent or `run` is not offered (read mode).

## More

| Task | Read |
|---|---|
| A reusable step in Gherkin, run on its own (preferred) | [references/templates.md](references/templates.md) |
| A domain step in YAML | [references/macros.md](references/macros.md) |
| Reusing a scenario: `I include` | [references/include.md](references/include.md) |
| Credentials and masking | [references/secrets.md](references/secrets.md) |
| CI, report formats, report.md in full | [references/reports.md](references/reports.md) |
