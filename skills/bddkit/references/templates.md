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
- A template is isolated. It sees its parameters and what its `Background` sets, nothing of the caller's variables. A macro body does see them, so when moving a macro to a template, make each variable it reads a parameter.
- `@exports(a,b,*)` is the only way back. Do not export a parameter, or use `*` when one exists: it comes back too and overwrites the caller's variable of that name. Plugin state (selected instance, last response) is shared.
- A call takes no table. A doc string needs `@docstring(<name>)` on the template, and the doc string arrives as `<<name>>`.
- Keep template folders out of `paths`: an overlap is exit 2. Folders are walked recursively, so one entry `steps/` holding per-environment subfolders takes every environment and the same step text twice is exit 2. Use `steps/env/${APP_ENV}/` in the config, and `--env <name>` to run a template of another environment.
- Run a template alone with `bddkit run steps/auth.feature`. It needs no parameters or an `Examples` table, whose columns are the parameters (plus the `@docstring` name) and whose cells may use `<<unique()>>`.
- `@requires` on a template is inherited by whoever calls it.
- Templates are not in `bddkit steps list`; read the scenario names. `bddkit doctor` checks every body.
