# The config file

`--config` is optional. `run`, `doctor` and `resource add` fall back to `$BDDKIT_CONFIG`, then to `./bddkit.yaml` or `./bddkit.yml` in the working directory. If both files are present, the command refuses and names both. bddkit does not search parent directories.

A relative `paths`, `macro_paths` or `templates` entry written in the config resolves against the folder of the config file, so `bddkit run --config module/bddkit.yaml` runs `module/features` from wherever it is started; an absolute one stays as it is. A path given on the command line or in the environment (positional paths, `file:LINE`, `--macro-paths`, `--templates`, `BDDKIT_PATHS`, `BDDKIT_MACRO_PATHS`, `BDDKIT_TEMPLATES`; a `${VAR}` inside the config is config text) resolves against the working directory.

The paths bddkit prints are relative to the working directory (absolute outside it), so a printed `module/features/a.feature:12` can be passed back to `run` as it is. A config that names its paths from the project root while living in a subfolder (`paths: [module/features]` in `module/bddkit.yaml`) is refused with exit `2`, naming the missing folder: write them relative to the config.

```yaml
concurrency: 8              # files in flight; a file is one tokio task
fail_fast: false            # stop starting files after the first failure
fail_on_skip: false         # exit 2 when a selected scenario has an unmet @requires
tags: []                   # run only these tags, "~name" excludes one; --tag replaces them
macro_paths: [macros/]    # a relative path here is relative to this file's folder
templates: [steps/]       # Gherkin step templates, never also in `paths`; see docs/reuse/templates/layout.md
paths: [features/]

resources:                  # every key is a group a plugin serves
  api:                      # the `api` plugin
    review:
      base_url: http://review.local
      default_headers: { X-Client: bddkit }
  db:                       # the `db` plugin
    default:
      dsn: postgres://${DB_USER}:${DB_PASS}@db:5432/review
      search_path: [app, public]

options:
  polling: { timeout_secs: 5, interval_ms: 100 }   # defaults for eventual assertions

evidence: [marked, failures]   # when a run has --events and no --evidence; see docs/evidence.md
```
