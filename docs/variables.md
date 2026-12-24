# Variables

Variables live for the whole feature file, so a later scenario can read what an earlier one produced. A plugin's per-scenario state (the request being built, the selected connection) resets per scenario. Files run in parallel; `@serial(name)` chains files that contend, `@priority(N)` moves one up the queue.

## Built-in values

A slot with one of these names is filled by bddkit, not from your variables. A name with parentheses is always a function. `run_id` and `null`, written without them, are reserved: they are resolved before your own variables, so a variable you set called `run_id` (plausible, if you extract one from a column) cannot be read through `<<run_id>>`.

| Slot | Value |
|---|---|
| `<<unique()>>` | A token unique within the run: `u`, the run's 12-character prefix and a counter. Every occurrence is a new value, also within one string. `unique(token)`, `unique(email)`, `unique(slug)` and `unique(url)` are aliases and give no address, slug or URL shape, so build the shape around it: `user-<<unique()>>@example.com`. |
| `<<unique(number)>>` | A number unique within the run: the Unix time the run started, in microseconds, plus a counter. It does not carry the run prefix. |
| `<<run_id>>` | The run's prefix that every `<<unique()>>` token carries. See [Cleaning up what a run created](#cleaning-up-what-a-run-created). |
| `<<uuid()>>` | A new UUID version 7 (time-ordered) on every occurrence, lowercase and hyphenated: `0193b5a0-7c2e-7d3f-9a1b-2c4d5e6f7a8b`. |
| `<<now()>>`, `<<today()>>` | The date and time, one reading per scenario. `live_now`, `live_today`, `run_now`, `run_today`, shifts, formats and offsets: [dates.md](dates.md). |
| `<<null>>` | A null value. The `db` plugin writes it as SQL `NULL`; the event stream shows it as JSON `null`. |

The prefix is drawn once per process and the counter only grows, so two tokens of one run never collide. Any other name followed by parentheses is an error: `unknown function`.

## Asserting over a variable

Text reaches a variable from many places: a response body, a column, a cookie, a plugin's published vars. The `variable` steps check and cut up that text wherever it came from:

| Step | Effect |
|---|---|
| `variable "<name>" should contain "<text>"` / `should not contain "<text>"` | plain substring |
| `variable "<name>" should match "<regex>"` / `should not match "<regex>"` | `regex` crate syntax, unanchored |
| `variable "<name>" should be empty` | empty or whitespace only |
| `variable "<name>" should contain JSON:` (doc string) | loose JSON matching, `@variableType` / `@arrayLength` / `@regExp` included; the `api` plugin's `the response body contains JSON` matches the same way |
| `variable "<name>" should equal JSON:` (doc string) | strict JSON matching, as `the response body equals JSON` in the `api` plugin |
| `variable "<name>" should not contain JSON:` (doc string) | the negation of `should contain JSON:` |
| `the JSON node "<path>" of variable "<name>" should have <count> elements` / `at least <count> elements` / `at most <count> elements` | how many elements a JSON path of the variable's text selects |
| `extract "<path>" from variable "<name>" as JSON as "<target>"` | the one node a JSON path of the variable's text selects, into `<target>`; `global` suffix makes it visible to every scenario of the file |
| `extract "<regex>" from variable "<name>" as "<target>"` | the first capture group of the first match into `<target>`; a regex with no group is an error; `global` suffix as above |

## JSON paths over a variable

The count steps and `extract … as JSON` read the same paths as the `api` plugin's JSON steps: keys, indexes, filters (`accounts[currency=usd].id`), comparisons and conversion functions. The [grammar is in the `bddkit-crate-json` README](https://github.com/bddkit/bddkit-crate-json/blob/v0.2.0/README.md#paths).

```gherkin
Then the JSON node "accounts[currency=eur]" of variable "out" should have at least 2 elements
When extract "accounts[currency=usd].id" from variable "out" as JSON as "accountUsd"
```

`extract` wants exactly one node. A path that selects none or several fails the step with class `input`, and the message says which: `2 elements of accounts match currency=eur; narrow the filter or use an index`. A path that ends in `#` (`accounts.#`, `accounts[currency=eur].#`) stores the count instead.

A count step counts by the rule of `#`: after a key or an index, the length of the array there; after a filter, the number of matches, 0 for none. A count that does not hold, a path the document does not have, or a path that reaches several arrays where `#` needs one is an `assertion` failure. A malformed path or a value of the wrong type for it is an `input` failure.

## Failures

A variable that is not set fails the step. So does a JSON step over a variable whose text is not JSON; the error names the variable and the parse error and does not report a mismatch. Every variable assertion, `should be equal to` included, fails on its first mismatch even under `I expect the next assertion to pass …`: nothing runs between two attempts, so the value cannot change and polling it would only burn the timeout. Under `… to hold for …` a passing one waits the whole period.

## Seeing values while debugging

The `debug` group prints to stderr and changes nothing in the scenario; with `--events` the three steps that print (`Show "<name>" variable`, `Show all variables`, `Print table:`) also record that text as evidence of their own step, whatever `--evidence` names, so a reader of the stream sees the value where it was shown. The `api` plugin adds `Print response …` steps of its own:

| Step | Prints |
|---|---|
| `Show "<name>" variable` | one variable, failing if it is not set |
| `Show all variables` | every variable in scope |
| `Print table:` (data table) | the table as written, `<<variables>>` filled in every cell, the header row included, each column as wide as its longest value |
| `I am in debug mode` / `I am not in debug mode` | turns on/off the debug output of plugins that provide one; each plugin decides what it prints |
| `I am collecting evidence` / `I am not collecting evidence` | prints nothing: marks the steps between the two for `--evidence=marked` (see [evidence.md](evidence.md)) |

```gherkin
And Print table:
  | order       | status          | total          |
  | <<orderId>> | <<orderStatus>> | <<orderTotal>> |
```

```
| order      | status | total  |
| ord-7f3a91 | paid   | 149.90 |
```

Under `concurrency` greater than 1 this output is not part of a file's atomic report, so two files' lines can interleave; run with `concurrency: 1` while debugging.

## Cleaning up what a run created

Data a run creates with `<<unique()>>` carries the run's prefix, and `<<run_id>>` gives that prefix to a step. A cleanup scenario passes `<<run_id>>` to a plugin step that selects by prefix and removes exactly what this run created, for example the records whose key starts with `u<<run_id>>`. How a plugin matches a prefix is described in that plugin's README.

`<<unique(number)>>` does not carry the prefix, so data keyed only by such numbers cannot be found through `<<run_id>>`. Select it by another value that carries a token, or by its key.

Put the cleanup in its own feature file and schedule it last:

```gherkin
@serial(demo) @priority(-100)
Feature: cleaning up what this run created
```

`@priority(-100)` makes the file last in its own chain, not last in the run. Chains run in parallel, so the cleanup file and the files whose data it removes belong in one `@serial(<name>)` chain; otherwise the cleanup can remove data another chain is still using.
