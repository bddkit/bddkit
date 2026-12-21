# Step templates

A scenario in a folder listed under `templates` is a step: its name is the step text. Prefer templates to macros and to `I include` for reusing steps.

```yaml
paths: [features/]
templates: [steps/common/, steps/env/${APP_ENV}/]
```

```gherkin
# steps/common/auth.feature
Feature: Auth steps

  Background:
    Given I use "shop" api

  @exports(buyer_id)
  Scenario: I register a buyer "{email:text}" with password "{password:secret}"
    Given the request body is:
      """
      {"email": "<<email>>", "password": "<<password>>"}
      """
    When I request "/register" using HTTP POST
    Then the response code is 201
    And extract "id" from JSON as "buyer_id"
```

```gherkin
# features/orders.feature
Given I register a buyer "anna@x.test" with password "<<anna_secret>>"
```

- In a template only `<<var>>` is a variable. `<x>` is plain text: a template file has no Outline expansion, so it is never replaced.
- The name is a Cucumber Expression: `{name}` (any text), `{name:type}`, `{name:secret}`. In quotes write `"{name:text}"`. The body reads a parameter as `<<name>>`.
- A template is isolated. It sees its parameters and what its `Background` sets, and the caller's variables its `@imports` names, nothing else. A macro body sees all of them, so when moving a macro to a template, make each variable it reads a parameter or an `@imports` name.
- `@exports(a,b,*)` is the only way back. A parameter, an import and the `@docstring` variable never come back through a glob: it skips them and `@exports(<parameter>)` is exit 2. Plugin state (selected instance, last response) is shared.
- `@imports(a,b)` lists the caller's variables the template reads (a secret stays secret). An unset one fails the call with class `input` before the `Background`; changes do not flow back (add `@exports`). An empty name, a glob, or a parameter/`@docstring` name is exit 2. A standalone run needs an `Examples` column for each import.
- A call takes no table. A doc string needs `@docstring(<name>)` on the template, and the doc string arrives as `<<name>>`.
- Keep template folders out of `paths`: an overlap is exit 2. Folders are walked recursively, so one entry `steps/` holding per-environment subfolders takes every environment and the same step text twice is exit 2. Use `steps/env/${APP_ENV}/` in the config, and `--env <name>` to run a template of another environment.
- Run a template alone with `bddkit run steps/auth.feature`. It needs no parameters or an `Examples` table, whose columns are the parameters (plus the `@docstring` and `@imports` names) and whose cells may use `<<unique()>>`.
- `@requires` on a template is inherited by whoever calls it.
- `bddkit steps list templates` (`--json`, `--env <name>`) lists them with `file:line`, parameters, `exports`, `imports` and `requires`; the first line of the text under `Scenario:` is the description `-v` shows. `bddkit doctor` checks every body.
