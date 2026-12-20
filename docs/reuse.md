# Step templates, macros and includes

## Step templates

In a template, a variable is `<<name>>` and `<name>` is plain text. `<name>` is replaced only in a test file, where it is an Outline placeholder.

A step template is a Gherkin scenario whose name is a step. A feature file calls it by that name, without a path, with any keyword. The scenarios live in their own folders, listed under `templates` in the config (flag `--templates`, variable `BDDKIT_TEMPLATES`; see [options](configuration/options.md)).

```gherkin
# steps/auth.feature
Feature: Auth steps

  Background:
    Given I use "shop" api

  @exports(buyer_id)
  Scenario: I am logged in as a buyer
    Given set variable "buyer_id" to "b-1"
```

```gherkin
# features/orders.feature
Scenario: Buyer sees own orders
  Given I am logged in as a buyer
  Then variable "buyer_id" should be equal to "b-1"
```

In a template file, every scenario is a template and `Feature:` is a title only. A template runs with a fresh set of variables: it sees what its own `Background` sets and nothing from the caller. The `Background` (and the one of the enclosing `Rule:`) runs on every call, before the body. Only the variables named in `@exports(a,b,*)` come back, and a variable that is secret inside stays secret for the caller. Plugin state is shared both ways: the instance a scenario selected, the last response and the rest carry across the call. `@serial`, `@priority`, `@evidence` and user tags on a template do nothing at a call.

The scenario name is a Cucumber Expression, as for macros: `{name}` is an untyped parameter, `{name:type}` a typed one, `{name:secret}` one whose value is hidden. `Scenario` and `Scenario Outline` declare them the same way. Inside the template a parameter is an ordinary variable, `<<name>>`, set before the `Background` runs. A call takes no table: it is exit 2 before the first request. A doc string needs `@docstring`, below.

```gherkin
# steps/auth.feature
Scenario: I register a buyer "{email:text}" with password "{password:secret}"
  Given the request body is:
    """
    {"email": "<<email>>", "password": "<<password>>"}
    """
  When I request "/register" using HTTP POST
  Then the response code is 201
```

A template takes a doc string when it carries `@docstring(<name>)`. The caller's doc string is interpolated in the caller's scope and put into the variable `<name>` of the template:

```gherkin
# steps/product.feature
@docstring(payload)
Scenario: I create a product with:
  Given the request body is:
    """
    <<payload>>
    """
  When I request "/products" using HTTP POST

# features/products.feature
When I create a product with:
  """
  {"sku": "<<sku>>"}
  """
```

A call with a doc string to a template without `@docstring`, and a call without one to a template that has it, is exit 2 before the first request, as is a name that is also a parameter of the template. A macro body cannot call a template that has `@docstring`. A plugin step that takes its doc string as written (a script for `exec`, for example) cannot hold `<<name>>` of the `@docstring` variable in the template body: the text would not be replaced there, so that is exit 2 too.

A call is checked like a macro call: the pattern accepts a literal of the type or a whole `<<…>>` slot, and a value that came through a slot is checked against the type after interpolation, a mismatch failing the step. When a test Scenario Outline calls a template, each expanded row is checked against the types before the first request, and a mismatch is exit 2. The call shows in the console, the reports and the event stream as written, with a literal in a `secret` parameter as `***`. The steps inside show `<<password>>`.

A template file has no Outline expansion, so the two syntaxes depend on the file:

| | Test file (`paths`) | Template file (`templates`) |
| --- | --- | --- |
| `<email>` | Outline placeholder, replaced when the file is parsed | text, never replaced, no warning |
| `<<email>>` | variable, read when the step runs | a parameter or another variable of the template, read when the step runs |
| `{email}` in a scenario name | text | parameter declaration |

A template can be run on its own, as a test of the template: `bddkit run steps/auth.feature`. Each run is a synthetic call. A template without parameters runs once, and a template with `Examples` runs once per row, with the row as the arguments: the cells are interpolated in an empty scope, so `<<unique()>>` and `<<today(+14d)>>` work and a variable does not exist, and the values are bound before the `Background`, which runs before the body. Every run starts with fresh variables, so the templates of one file never see each other's, which is an exception to the rule that variables live for a whole file. Nothing is returned to a caller, but a name in `@exports` that the body did not set fails the row, as it fails a call. The `Examples` columns must be exactly the parameters plus the `@docstring` name, whose cell is the doc string. A cell that is not a whole `<<…>>` slot must be of the parameter's type, and a whole slot is checked when it is bound; either mistake is exit 2 before the first request. A row is named after the template with the cells filled in and a `secret` cell written `***`, in the console, `list`, the reports and the event stream, where `scenario_started` carries `template: true`.

A file argument runs the runnable templates and skips the rest without a message: those that take parameters or a doc string and have no `Examples`. `bddkit run steps/auth.feature:LINE` on such a template is exit 2 with the reason. A folder argument takes no templates, so `bddkit run steps/` and `bddkit run .` run tests only. `@serial`, `@priority`, `@evidence`, other tags and `--tag` act as on any scenario. There is no caller, so the plugin instances are each group's default; a template that needs another one selects it itself, in its `Background` for example.

Templates and tests do not share files. A `templates` folder that is, contains or sits inside a `paths` folder, by real path, is exit 2 before the first request, and a failed `doctor` row. A positional argument of `run` is not a `paths` entry. A `templates` folder that does not exist is not an error: `doctor` marks it with `!`. `list` and `list-all` never show template files.

The names of all templates are checked on every run. A file that does not parse or a name that does not compile is exit 2. So is the same text in two places, or a template that can match a built-in step, a plugin step declared as an expression, a macro or another template; the message names both places. A plugin step declared with a regular expression cannot be compared in advance: an overlap shows as an ambiguous step on the calling line, also before the first request.

The body of a template is checked only when a selected scenario reaches it, through a call, a macro or an include, the same way an included file is. A library of templates for a plugin that is not loaded therefore fails only the suites that call it. `doctor` checks every body: a problem in a reached one is a failed row, in an unreached one a `!` row, `template "…" is called by no scenario in this suite and would fail: …`.

`I include` of a template file is exit 2 with the call line, `call it as: Given <name>`. `I include` of an ordinary feature file from inside a template works as anywhere else, its path relative to the template file. Templates, macros and includes share one limit: a cycle, or a nesting over 16 levels, is exit 2.

## Macros

A macro file is a YAML list of `step:` templates with a `do:` body. A template is a [Cucumber Expression](https://cucumber.io/docs/cucumber/cucumber-expressions/): `(main )` is optional text, `post/article` an alternation, and `\(`, `\/`, `\{`, `\\` mean the character itself. Parameters use a bddkit extension, because Cucumber's own parameters have a type but no name: `{title}` is a named parameter that matches any text, `{n:uint}` restricts it to a type (`uint`, `int`, `float`, `word`, or `method` for an HTTP method), and `{pw:secret}` marks the value as a secret to hide (see Privacy). Whether a typed parameter takes quotes in the `.feature` text is decided by its type, for a parameter written bare: `uint`, `int`, `float`, `word` and `method` accept `5` and `"5"` alike, `text` and `secret` accept only `"…"` (the quotes are added for you), and an untyped `{title}` matches exactly what the template says. Quotes you write into the template are always literal, so `"{n:uint}"` keeps them mandatory. An untyped parameter inside them, `"{title}"`, still matches any text, quotes included, so it can take far more than the quoted value and make two templates conflict: write `"{title:text}"`, which stops at a quote (`bddkit doctor` warns about the untyped form). Because a typed parameter may now also stand without quotes, a template that puts an untyped `"{x}"` before one (`the "{path}" page answers {code:uint}`) can overlap a built-in step that ends in a quoted `any` parameter and is refused at startup; type the quoted one `{path:text}`. The body refers to a parameter as `<<title>>`.

An alternation takes the whole word between spaces, optional parts included: `(the )post/article` means `(the )post` or `article`, not an optional `the` in front of either.

A typed position also accepts a whole `<<variable>>`, and the variable's value is checked against the type when the step runs: `I sleep <<seconds>> seconds` works, and a value that is not a number fails that step. The same holds for the typed positions of the core's own steps (seconds and milliseconds) and of a plugin's (the `api` plugin's status code and HTTP method, say).

A literal `(`, `)`, `/`, `\` or `{` in a template must be escaped. Unescaped, a malformed template (an unclosed `{`, an invalid escape, a `/` next to a parameter as in `"/users/{id}"`) is refused at load with an error naming the file and line, and a well-formed one that no longer reads as intended (`(setup)`, `a/b`) stops the run before the first request with an "unknown step" for every caller.

## Including other feature files

Scenarios often follow the same setup steps, and duplicating them across files gets tedious. `I include "<file>"` pulls one scenario from another feature file and runs it inline. The included scenario has access to the same plugin instances and what they hold (an HTTP exchange or a database connection, for two), so the caller can reuse setup work and inspect what it left behind. Variables are isolated: the included scenario runs in a fresh `VarStack`, so the caller's globals are invisible inside it, and only variables declared via the `@exports` tag come back.

| Step | Effect |
|---|---|
| `I include "<file>"` | Runs the file's sole scenario. A Scenario Outline with no `Examples:` block at all is a plain Scenario for this purpose, run as written. A Scenario Outline with an `Examples:` table is only includable this way if that table holds exactly one data row; more than one row (or an Examples table present with zero data rows) requires a `with:` table to pick one, and is otherwise a validation error; the included scenario's plugin state flows back to the caller, but variables are isolated |
| `I include "<file>" scenario "<name>"` | Runs the scenario named exactly `<name>` from `<file>`. No match, or more than one scenario sharing that name, is a validation error |
| `I include "<file>" with prefix "<p>"` / `I include "<file>" scenario "<name>" with prefix "<p>"` | Same as above, but every exported variable comes back renamed `<p>_<name>` instead of `<name>` |

A `with:` table feeds a single row of parameters into an included Scenario Outline. The table must have exactly one data row (a header row plus one values row); anything else (zero data rows, or two or more) is a hard validation error, "with: must have exactly one data row." The caller builds the cells by interpolating `<<...>>` values against the caller's own variables, not the included file's scope. `with prefix "<p>"` can be combined with a `with:` table (`I include "<file>" with prefix "<p>" with:`). The prefix comes first, since `as "<name>"` elsewhere already means "store the export in `<name>`", not "prefix it". The included scenario's `@exports(a,b,*)` tag declares which result variables come back to the caller; undeclared variables are discarded when the scenario ends. `@exports(*)` brings back all of them, `@exports(user_id,token)` brings back only those two. The comma-separated names take no space between them, since Gherkin tags cannot contain spaces. For a scenario with no `@exports` tag, nothing returns. A prefix renames every exported variable the same way, including ones matched by a `*` glob. This lets the same flow be included twice in one scenario (registering a buyer, then a seller) without the second call's exports overwriting the first's.

The include itself causes no reset. The plugin instances a scenario selected, and each one's per-scenario state, carry across the include boundary unchanged: the last HTTP response, the current API with its headers, the current database connection. Separately, a plugin's instance selection resets to its group's default, but only at an ordinary scenario boundary, and an include does not introduce one. Variables do not carry across: only what the `@exports` tag names comes back, and all other variables are discarded.

Macros and includes share one limit: calls nest up to 16 levels deep over any mix of the two, and a call chain that returns to a macro or an included scenario already open is a cycle (file A includes file B which includes file A; a macro that includes a file which calls the macro). Both are checked at validation time, exit 2 before the first request, with the whole chain and a `file:line` for every call. `bddkit doctor` reports the same failure. An `I include` in a macro body is followed at startup for every macro, called or not, so a missing file or a path that is not a literal there is exit 2 as well. The path `"<file>"` is a compile-time literal (a string, never a variable) and is resolved relative to the directory of the feature file that wrote the step. A missing file, a file that isn't `.feature`, or, when `scenario "<name>"` is used, a name that matches zero or more than one scenario in the resolved file, is caught at validation time, before the first request.

`bddkit doctor` adds two hints under its `steps` row, with `file:line`, and never fails on them. The first is a plugin step on the line right after an `I include` that reads state and sets a variable (the `api` plugin's `extract … from JSON`, `cookies` or `response body`, for one). Such a step reads the response the helper happened to leave last, which changes the day the helper sends one more request; export the value with `@exports` instead. The second is an `@exports` name that no `set variable`, `extract … as`, macro or nested include in the helper writes. A step gets the first hint only when its plugin declares that it reads state and sets a variable. A plugin step counts towards the second through the variables it declares; a helper with a plugin step that declares nothing gets no second hint at all, because a plugin can publish variables `doctor` cannot see.

## Known limitations

Deliberately out of scope:

- Calling every scenario in a file, or every Examples row of a Scenario Outline, in one include step. It would require a new step form that has not yet been designed.
