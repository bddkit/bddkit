# Including other feature files

`I include "<file>"` runs one scenario from another feature file inline, so setup steps need not be copied across files. [Step templates](templates/README.md) cover the same need with a step name instead of a path.

The included scenario shares the plugin instances and what they hold (an HTTP exchange or a database connection, for two), so the caller can reuse the setup and inspect what it left behind. Variables are isolated: the included scenario runs with a fresh set of variables, the caller's are invisible inside it, and only variables declared in an `@exports` tag come back.

| Step | Effect |
|---|---|
| `I include "<file>"` | Runs the file's sole scenario. A Scenario Outline with no `Examples:` block runs as a plain Scenario. With an `Examples:` table it is includable this way only if the table has exactly one data row. More or fewer rows need a `with:` table, and are otherwise a validation error. |
| `I include "<file>" scenario "<name>"` | Runs the scenario named exactly `<name>` from `<file>`. No match, or more than one scenario with that name, is a validation error. |
| `I include "<file>" with prefix "<p>"` and `I include "<file>" scenario "<name>" with prefix "<p>"` | As above, but every exported variable comes back as `<p>_<name>` instead of `<name>`. |

## Parameters and exports

A `with:` table feeds one row of parameters into an included Scenario Outline. It has a header row and exactly one values row. Zero or two or more data rows is a validation error, "with: must have exactly one data row." The caller builds the cells by interpolating `<<...>>` against its own variables, not the included file's. A prefix can be combined with a table (`I include "<file>" with prefix "<p>" with:`), and it comes first, because `as "<name>"` elsewhere means "store the export in `<name>`".

The included scenario's `@exports(a,b,*)` tag declares which variables come back. `@exports(*)` returns all of them and `@exports(user_id,token)` only those two. The names take no space between them, since Gherkin tags cannot contain spaces. A scenario with no `@exports` tag returns nothing, and every other variable is discarded when it ends. A prefix renames every exported variable the same way, including those matched by a `*` glob, so the same flow can be included twice (registering a buyer, then a seller) without the second call overwriting the first's exports.

An include causes no reset. The plugin instances a scenario selected, and each one's per-scenario state, carry across the boundary: the last HTTP response, the current API with its headers, the current database connection. A plugin's instance selection returns to its group's default only at an ordinary scenario boundary, and an include is not one.

## Checks

Templates, macros and includes share one limit: calls nest up to 16 levels deep over any mix of the three. A call chain that returns to a macro or an included scenario already open is a cycle (file A includes file B which includes file A, or a macro that includes a file which calls the macro). Both are exit 2 before the first request, with the whole chain and a `file:line` for every call, and `bddkit doctor` reports the same failure.

The path `"<file>"` is a literal, never a variable, and is resolved relative to the directory of the feature file that wrote the step. A missing file, a file that is not `.feature`, and a `scenario "<name>"` that matches no scenario or more than one in the file are all caught before the first request. An `I include` in a macro body is followed at startup for every macro, called or not, so a missing file or a path that is not a literal there is exit 2 as well.

`bddkit doctor` adds two hints under its `steps` row, with `file:line`. They never fail the run.

- A plugin step on the line right after an `I include` that reads state and sets a variable (the `api` plugin's `extract … from JSON`, `cookies` or `response body`, for one). Such a step reads the response the helper happened to leave last, which changes the day the helper sends one more request. Export the value with `@exports` instead. A step gets this hint only when its plugin declares that it reads state and sets a variable.
- An `@exports` name that no `set variable`, `extract … as`, macro or nested include in the helper writes. A plugin step counts through the variables it declares, so a helper with a plugin step that declares nothing gets no hint, because a plugin can publish variables `doctor` cannot see.

## Known limitations

Calling every scenario in a file, or every `Examples` row of a Scenario Outline, in one include step is out of scope. It needs a new step form that has not been designed.
