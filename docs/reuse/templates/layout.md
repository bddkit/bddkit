# Where templates live

The `templates` key lists the folders (see [options](../../configuration/options.md) for the flag and the variable). A folder is walked recursively, as `paths` is, and a file that two entries reach counts once, by its real path. Every scenario in those files is a template, as many to a file as you like. An ordinary feature file declares none.

```yaml
paths: [features/]
templates: [steps/common/, steps/env/${APP_ENV}/]
```

## Per environment

A step that differs by environment gets one implementation per environment, each in its own folder, and the config picks the folder with `${APP_ENV}`. The value is the environment the run selected: `--env`, else the `APP_ENV` of the process, else the one in `.env`, else `dev` (see [env](../../configuration/env.md)).

```text
steps/common/auth.feature        # in every environment
steps/env/dev/session.feature    # "I am logged in as a buyer" for dev
steps/env/sand/session.feature   # the same step text for sand
```

A single entry `templates: [steps/]` does not work for this layout. The walk is recursive, so it takes the implementations of every environment, and the same step text in two files is exit 2 naming both places.

`${APP_ENV}` is expanded only in the text of the config file. In a flag or a variable the shell expands it, from the process's `APP_ENV` and not from `--env`, so write per-environment paths in the config. A folder that does not exist, such as `steps/env/prod/` for an environment with no steps of its own, is not an error. `doctor` marks it with `!`, because a typo in a path would otherwise turn every call into an unknown step.

To run a template of another environment, select that environment: `bddkit run --env sand steps/env/sand/session.feature`. Without `--env sand` the file is not in the templates of the selected environment, so it runs as an ordinary test file, with its `<x>` replaced and its `{x}` left as text.

## Templates and tests stay apart

A `templates` folder that is, contains or sits inside a `paths` folder, by real path, is exit 2 before the first request, and a failed `doctor` row. If `steps/` sits inside a `paths` folder, `steps/common/` overlaps it, so the folders of other environments never reach a run. `--paths` and `BDDKIT_PATHS` are checked the same way. A positional argument of `run` is not a `paths` entry.

`list` and `list-all` never show template files.
