# Options: config key, flag and environment variable

Every option can be set three ways, and the highest wins: flag, then environment variable, then config key, then the default. Lists fold the same way, lowest layer first: `*_only` discards what is below it, the other form appends to it.

| Config key | Flag | Environment variable |
|---|---|---|
| `privacy.words` / `words_only` | `--privacy-words` / `--privacy-words-only` | `BDDKIT_PRIVACY_WORDS` / `BDDKIT_PRIVACY_WORDS_ONLY` |
| `privacy.fields` / `fields_only` | `--privacy-fields` / `--privacy-fields-only` | `BDDKIT_PRIVACY_FIELDS` / `BDDKIT_PRIVACY_FIELDS_ONLY` |
| `privacy.min_length` | `--privacy-min-length` | `BDDKIT_PRIVACY_MIN_LENGTH` |
| `privacy.reveal` | `--privacy-reveal` (or `--reveal`) | `BDDKIT_PRIVACY_REVEAL` |

A list flag or variable takes comma-separated words. An empty variable is unset, so only a flag or the config can say "replace with nothing". A boolean accepts `true`, `false`, `1` and `0`; anything else is exit 2 in `run` and a failed row in `doctor`. `sensitive_headers` and `sensitive_headers_only` belong to one API resource, so they exist as config keys only.

The same rule covers the run's own options. `run` and `doctor` read them the same way (`--tag` and `--fail-fast` are `run`'s alone). A malformed value is exit 2 in `run` and a failed `config` row in `doctor`:

| Config key | Flag | Environment variable |
|---|---|---|
| `concurrency` | `--concurrency` | `BDDKIT_CONCURRENCY` |
| `fail_fast` | `--fail-fast` (`--fail-fast=false` overrides a config that says true) | `BDDKIT_FAIL_FAST` |
| `fail_on_skip` | `--fail-on-skip` (`--fail-on-skip=false` overrides a config that says true) | `BDDKIT_FAIL_ON_SKIP` |
| `tags` | `--tag` (repeatable) | `BDDKIT_TAG` (comma-separated) |
| `paths` | positional paths (relative to the working directory) | `BDDKIT_PATHS` (comma-separated) |
| `macro_paths` | `--macro-paths` (comma-separated) | `BDDKIT_MACRO_PATHS` |
| `templates` | `--templates` (comma-separated; also on `list`, `list-all` and `steps list`) | `BDDKIT_TEMPLATES` |
| `default_<group>` (`default_api`, `default_db`, `default_srp`, or a plugin group's) | `--default <group>=<name>` (repeatable; `--default-api` / `--default-db` / `--default-srp` are aliases) | `BDDKIT_DEFAULT_<GROUP>` (`BDDKIT_DEFAULT_API`, …) |
| `options.polling.timeout_secs` / `interval_ms` | `--options-polling-timeout-secs` / `--options-polling-interval-ms` | `BDDKIT_OPTIONS_POLLING_TIMEOUT_SECS` / `BDDKIT_OPTIONS_POLLING_INTERVAL_MS` |

`concurrency: 0` runs as 1. A flag or variable for a list (`tags`, `paths`, `macro_paths`, `templates`) replaces the config's list instead of adding to it. There is no `_only` form, because adding to a tag filter or a path list is rarely what anyone means. A committed `fail_fast: true` changes CI behaviour, so CI can set `BDDKIT_FAIL_FAST=false`. The polling pair sets the global default only; a resource's own `options` still override it.

`<GROUP>` is the group name upper-cased with every character that is not a letter or a digit replaced by `_`, so `my-group` reads `BDDKIT_DEFAULT_MY_GROUP`. Two groups whose names differ only in case or symbols share one variable, so name such a group's default with the flag or the config. The variable is read for `api`, `db` and `srp` always and for a plugin group only when the config declares it. A group nothing declares, or a name its group does not declare, is exit 2.

Debug mode stays a step (`I am in debug mode`), and `--lang` / `BDDKIT_LANG` belong to `steps list`.
