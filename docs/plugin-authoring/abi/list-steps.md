# `bddkit_list_steps`

An array at the top level:

```json
[
  { "pattern": "^I upload file \"(?P<file>[^\"]+)\" to \"(?P<bucket>[^\"]+)\"$", "group": "s3", "kind": "action",
    "description": "uploads a local file to the bucket this instance is configured for" },
  { "pattern": "^the bucket should contain \"(?P<key>[^\"]+)\"$", "group": "s3", "kind": "assertion",
    "description": "asserts an object with this key exists in the bucket" }
]
```

- `pattern` (string): a Rust `regex` crate pattern. Anchor it with `^…$`. Each capture group becomes one positional argument at dispatch, in order. A step declares `pattern` or `expression`, exactly one of the two.
- `expression` (string): a Cucumber expression with bddkit's `{name:type}`, compiled by the same parser as a built-in step, so the step gets what a built-in gets: `I ship {count:uint} to {city}`. The types are `text` (the default, written in quotes), `secret` (`text` whose literal is written `***` in every step text shown and whose value joins the secret set), `any`, and the typed `uint`, `int`, `float`, `word` and `method`, which take a literal of the type or a whole `<<slot>>`, with or without quotes. A wrong literal stops the run before the first request and names the parameter; a slot holding a wrong value fails the step as an `input` failure, and your plugin is not called. `args` holds one value per parameter, in declaration order, quotes removed, whichever form the step was written in. An optional part `(text)` cannot hold a parameter, so declare two steps instead. `bddkit steps list` prints the expression's template (`I ship <count> to "<city>"`).
- `group` (string, required): must be one the manifest claims.
- `kind` (string, required): `"action"` or `"assertion"`. Only an assertion may answer `not_yet`, and only an assertion consumes an armed eventual-assertion modifier.
- `negative` (boolean, optional, default `false`): set it on an assertion that passes when something is absent or does not match: `the bucket should not contain "<key>"`. An assertion that checks a value is not negative, whatever its wording: `status should be 404` is not. The mark changes nothing in how the step runs; `bddkit steps list` shows `assertion, negative` for it (`"negative": true` under `--json`), so that a reader can tell a scenario which only asserts absence. `negative: true` on an `action` fails the load, naming the plugin and the step. Under `--json` each row also carries `sets_vars` as declared, with `{name}` unfilled: `null` for a step that declares no effects, for every builtin and for the host's `I use` row, `[]` for a step that declares only `reads` or `writes`.
- `utility` (boolean, optional, default `false`): set it on a step that prepares or waits and says nothing about the behaviour under test, so that a viewer of the event stream can fold it away: the stream carries `utility: true` on that step's `step_started`, and `bddkit steps list --json` shows it on the row. Set it on a wait (`I wait for the page to settle`) or on a screenshot taken for evidence. Do not set it on a click, a request or a check, nor on an explanation written for a human, such as a note on a page: those are what the scenario says. It is allowed on an action and on an assertion alike, unlike `negative`, but an assertion is rarely utility, since a check is part of what a scenario claims. The mark changes nothing in how the step runs. A plugin built before the key existed loads unchanged, and its steps carry no mark.
- `description` (string, optional): one line stating the step's effect, shown by `bddkit steps list --config <file> -v`. bddkit never translates a plugin's text, so localizing it is up to the plugin. Omit it and the step lists without a description.
- `secret_groups` (array of integers, optional, default `[]`): the capture groups of `pattern` that hold a secret, **counted from 1 like the regex groups themselves**: `[2]` is the second `(…)`, which arrives as `args[1]`. The host treats such a group as it treats a `{name:secret}` parameter of a built-in step: a literal in it is written `***` in the step text the console, the reports and the stream show (a value that came through a `<<variable>>` is left as written), its value is registered with the privacy filter, and its slot is `***` in `step_started.vars`. A number no group has is refused at load, since it would protect nothing. The groups are unnamed, so this key is the only way to mark them. It applies to `pattern` steps; on an `expression` step it is refused at load, because `{name:secret}` says it there.
- `wants_vars` (boolean, optional, default `false`): the step reads the file's variables: the dispatch request carries `vars` for it (see `bddkit_dispatch`) and for no other step, so a plugin neither receives values it never asked for nor makes the host serialize them.
- `raw_docstring` (boolean, optional, default `false`): the host does not interpolate this step's doc string. It arrives exactly as written, so a literal `<<` is plain text. The key is for steps whose doc string is code (a script): a value spliced into code can change what the code means, so such a step reads values through `vars` instead. `args` and `table` cells are still interpolated. The doc string reaches the plugin dedented but with the leading newline and the trailing newline gherkin keeps, in the interpolated and the raw case alike; count the leading newline when you map a line of the script back to a line of the feature file.
- `reads`, `writes` (arrays of strings, optional): the state the step uses and leaves behind, in your plugin's own vocabulary, scoped to the plugin: `response`, `page`, `process:{name}`. `reads` feeds `bddkit doctor`'s include hints; `writes` feeds no hint today and only makes the step known. Neither changes anything in a run.
- `sets_vars` (array of strings, optional): the variables the step writes: `{name}` (the raw value of parameter `name`), a fixed name, or a trailing `*` for a family (`last_insert_*`, `{prefix}_*`). A family matches an `@exports` name by prefix and is never reported.

## Step effects

Step effects are those three keys. A `{param}` in any of them is filled with the parameter's raw text, or for a `pattern` step with a named capture group's; a name the step does not have, a secret one (`doctor` prints what it holds), or any group of a `pattern` with `secret_groups` (a group can nest inside a secret one, so declare such a step as an `expression`) is refused at load. A step that declares none of the three is unknown, and so is one where a placeholder's value holds a `<<slot>>` or an Outline `<column>`. A step that declares any of them is known and sets exactly what `sets_vars` lists, so a step that writes nothing and uses no state says `"sets_vars": []`. `doctor` reads them for two hints, shown under its `steps` row and never failing it:

- A step right after an `I include` that `reads` some state and `sets_vars` a variable the helper does not export gets `extract "<name>" reads the <state> the include left behind; export the value from the helper instead`. A reader that sets nothing gets no hint, and a family gets none, having no one name to export.
- An `@exports` name no step of the helper writes is reported, with `sets_vars` standing in for what a plugin step writes. An unknown step makes `doctor` give up on the helper: it reports nothing rather than guess.

## Named capture groups

Name your capture groups in a `pattern`. `bddkit steps list` renders a pattern as a template by replacing each group with its name, so `(?P<bucket>[^"]+)` reads as `<bucket>`, and a bare `([^"]+)` becomes `<value1>`. Named groups stay addressable by index, so dispatch is unchanged.

## Step identity

**The index of a step in this array is its identity.** It is the `u32` the host passes to `bddkit_dispatch`, so the array's order is part of your plugin's internal contract with itself. Dispatch on the index, and keep the `match` arms and the array in one place so they cannot drift.

## Matching and ambiguity

The `regex` crate has no backtracking and no lookahead. Patterns are matched against the raw step text, before any variable interpolation, so a pattern can never depend on a variable's value.

If your pattern also matches a bddkit built-in step, another plugin's step, or a macro, that step is ambiguous: the run stops before the first request with a message listing every definition that matched. No definition wins, so nothing is silently shadowed, and the step does not run. Make your patterns specific. An `expression` is checked harder: one that can overlap a built-in step, a macro or another plugin's `expression` stops every run at startup with `conflicts with`, whether or not a scenario uses it, as a macro does.
