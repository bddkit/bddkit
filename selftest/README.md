# Self-test: bddkit testing bddkit

Scenarios that run the `bddkit` binary on a scratch project and assert on what it printed and wrote. A bddkit feature can only see what a system under test returns, so the console, the reports and the event stream of a nested run are reached through the published [`exec`](https://github.com/bddkit/bddkit-exec) plugin.

The fixtures here fail on purpose, so this suite is for the core's own CI, not a demonstration.

## Running it

From the repository root:

```bash
cargo build
./target/debug/bddkit plugin install exec        # once; installs into your user layer
./target/debug/bddkit run --config selftest/bddkit.yaml
```

`BDDKIT_BIN` names the binary the scenarios run, `target/debug/bddkit` by default. To keep the plugin out of your user layer, point `BDDKIT_DIR` at a scratch directory for both commands.

## Layout

| Path | What |
|---|---|
| `bddkit.yaml` | the suite's config: the `exec` group, anchored at the repository root |
| `macros.yaml` | `I run the masking fixture "<config>" with options "<options>"`, `I run the annotations fixture and read it through "<filter>"` |
| `features/privacy.feature` | what must stay out of the console, the JUnit report and the stream |
| `features/failure_classes.feature` | the class of each failure in the summary, the JUnit `type` and the stream |
| `features/annotations.feature` | the order, numbering and comments of `section`, `step_disabled` and `comment`, and what a description keeps, in the stream |
| `features/examples_tags.feature` | the tags an outline row carries from its `Examples:` block, in `--tag` and in the stream |
| `features/evidence.feature` | the `attempt` number on the evidence of a polled step, in the stream |
| `features/requires.feature` | what a skipped `@requires` scenario shows in the console, JUnit, Cucumber JSON and the stream, and that `--fail-on-skip` exits 2 naming it, and the `via "<step>", <file>:<line>` a requirement inherited from a template adds to the reason |
| `features/templates.feature` | a secret exported by a step template is `***` in the caller's console output, a `templates` folder inside `paths` is exit 2, a secret cell of a template run on its own is `***` in the row name and the failure, and a failure inside nested templates ends with one `(template <file>:<line>)` per call, innermost first, in the console and JUnit |
| `features/interrupt.feature` | one SIGINT leaves no process of a plugin alive: when a later step asks for a new instance during the cleanup, and when the signal arrives during the file-end cleanup |
| `features/dates.feature` | a suite that uses every date function passes |
| `features/hold.feature` | a held assertion fails a run whose state appears late |
| `features/list.feature` | `bddkit list`: the rows it prints, that a config secret in a scenario name is masked, the exit 2 error object, and that a file that does not parse is listed with its error while `run` over it stays exit 2 |
| `fixtures/interrupt/` | a project whose `stubborn` process ignores SIGTERM, and `interrupt.sh`, which runs one of its features, interrupts the run, and prints the exit code and the number of processes left behind (it kills them) |
| `fixtures/hold/` | a project whose process prints after a second what a held assertion says it never prints |
| `fixtures/dates/` | a project with one scenario over the date functions, built-in steps only |
| `fixtures/templates/` | a project whose test calls a template that exports a secret, then fails on purpose, a template with a secret `Examples` cell that fails when run on its own, two nested templates whose inner step fails, and a template with an unmet `@requires`; its `templates` folder is outside `paths` |
| `fixtures/examples_tags/` | an outline with two `Examples:` blocks, one tagged, and the jq filter that prints each started scenario with its tags |
| `fixtures/masking/` | a project whose eight scenarios fail on purpose, with a config per variation (default, `words_only`, a committed `reveal`) |
| `fixtures/polling/` | a project with one eventual assertion that times out, and the jq filter that prints the `attempt` of each evidence event |
| `fixtures/annotations/` | a project with one scenario that fails halfway, and the jq filters (`order`, `numbers`, `comments`, `description`) that put its stream on one line |
| `fixtures/plugin_utility/` | a project that runs one `exec` step marked `utility` and one that is not, and the jq filters that read the mark from the stream and from `steps list --json` (needs `exec` 0.5.0 or later) |
| `fixtures/requires/` | a project with one scenario whose `@requires` is not met and one that runs |
| `out/` | what the nested run wrote; git-ignored |

The Rust acceptance tests in `tests/` are still the gate that needs no plugin download. Both feature files write `out/`, so they share a `@serial(selftest)` chain. This suite proves the same behaviour end to end, from the user's side of the binary.
