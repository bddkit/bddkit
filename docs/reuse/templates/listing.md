# Listing templates and macros

`bddkit steps list` shows the templates and the macros of the suite next to the built-in and plugin steps, under the groups `templates` and `macros`. Each is printed with the `file:line` where it is written, and `bddkit steps list templates` narrows the output to one group.

```console
$ bddkit steps list templates -v
templates:
  I register a buyer "<email>" aged <age>  steps/common/auth.feature:5
    Registers the buyer.
```

The description under `-v` is the first line of the free text under `Scenario:`.

The template folders follow `--env <name>` and `--env-local-from <dir>` as they do for `run`. With `templates: [steps/common/, steps/env/${APP_ENV}/]`, `steps list --env sand` lists the sand implementation of an environment step and not the dev one. `--templates` and the variable `BDDKIT_TEMPLATES` replace the config's `templates`, and `BDDKIT_MACRO_PATHS` replaces `macro_paths`.

With `--json` every step has `source`: `builtin`, `plugin`, `template` or `macro`. A template or a macro also has `kind: "call"`, `file`, `line`, `params` (name and type of each parameter), `exports` and, for a template, `imports`. A template has in addition `requires`, the `@requires` tags on it, on its rule and on its feature as `env:NAME` or `cmd:NAME` (not those of the templates it calls), and `docstring`, the variable of its `@docstring` tag when it has one.

A template or macro file that does not load is exit 2. `--no-config` lists the built-in steps only.
