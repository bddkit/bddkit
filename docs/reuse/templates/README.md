# Step templates

In a template, a variable is `<<name>>` and `<name>` is plain text. `<name>` is replaced only in a test file, where it is an Outline placeholder.

A step template is a Gherkin scenario whose name is a step. A feature file calls it by that name, without a path, with any keyword. The scenarios live in their own folders, listed under `templates` in the config (flag `--templates`, variable `BDDKIT_TEMPLATES`; see [options](../../configuration/options.md) and [where the folders go](layout.md)). Templates are the recommended way to reuse steps. [Macros](../macros.md) and [`I include`](../includes.md) stay, and the macros page says what changes when a macro becomes a template.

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

## What a call does

In a template file, every scenario is a template and `Feature:` is a title only. A template runs with a fresh set of variables: it sees what its own `Background` sets and nothing from the caller, except the variables [`@imports`](imports.md) names. The `Background` (and the one of the enclosing `Rule:`) runs on every call, before the body. Only the variables named in `@exports(a,b,*)` come back, and a variable that is secret inside stays secret for the caller. A name in `@exports` that the template did not set fails the call. Parameters and imports never come back through a glob: `*` or `buyer_*` skips them, and an explicit `@exports(email)` for a parameter is exit 2. The variable named by `@docstring` counts as a parameter.

Plugin state is shared both ways: the instance a scenario selected, the last response and the rest carry across the call. `@serial`, `@priority`, `@evidence` and user tags on a template do nothing at a call. A `@requires` tag on a template applies to the caller, see [requires](../../requires.md).

The call shows as one step in the console and the reports. When a step inside the template fails, the console prints the call, then the file and line of the step that failed and its text, and ends the message with `(template <file>:<line>)`, the template file and the line of the scenario that ran. A template called from a template adds one such line per level, the innermost first. In the [event stream](../../reports/event-stream.md), the steps of the template that follow the failed one are `step_skipped`.

## Parameters

The scenario name is a Cucumber Expression, as for macros: `{name}` is an untyped parameter, `{name:type}` a typed one, `{name:secret}` one whose value is hidden. `Scenario` and `Scenario Outline` declare them the same way. Inside the template a parameter is an ordinary variable, `<<name>>`, set before the `Background` runs. A call takes no table: it is exit 2 before the first request. A doc string needs [`@docstring`](docstring.md).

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

A call is checked like a macro call: the pattern accepts a literal of the type or a whole `<<…>>` slot, and a value that came through a slot is checked against the type after interpolation, a mismatch failing the step. When a test Scenario Outline calls a template, each expanded row is checked against the types before the first request, and a mismatch is exit 2. The call shows in the console, the reports and the event stream as written, with a literal in a `secret` parameter as `***`. The steps inside show `<<password>>`.

## The two syntaxes

A template file has no Outline expansion, so the two syntaxes depend on the file:

| | Test file (`paths`) | Template file (`templates`) |
| --- | --- | --- |
| `<email>` | Outline placeholder, replaced when the file is parsed | text, never replaced, no warning |
| `<<email>>` | variable, read when the step runs | a parameter or another variable of the template, read when the step runs |
| `{email}` in a scenario name | text | parameter declaration |

A test Scenario Outline that calls a template is unchanged: its `<col>` is replaced before the step is matched, and a placeholder that has the name of a template parameter means nothing to the template.

More: [running a template on its own](runs.md), [passing a doc string](docstring.md), [reading the caller's variables](imports.md), [folders and environments](layout.md), [what is checked at start](checks.md), [listing them](listing.md).
