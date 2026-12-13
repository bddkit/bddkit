# Install, upgrade and the first suite

```bash
curl -fsSL https://raw.githubusercontent.com/bddkit/bddkit/main/install.sh | sh
```

```powershell
irm https://raw.githubusercontent.com/bddkit/bddkit/main/install.ps1 | iex
```

The scripts install a prebuilt binary from the [latest release](https://github.com/bddkit/bddkit/releases/latest) into `~/.local/bin` (`%LOCALAPPDATA%\bddkit\bin` on Windows). Builds exist for Linux (x86_64/aarch64), macOS (x86_64/aarch64) and Windows (x86_64). `install.sh` also works from Git Bash, MSYS2 and Cygwin: it hands off to `install.ps1`. The Linux binaries run on glibc 2.34 or newer (RHEL 9 and its clones, Ubuntu 22.04, Debian 12 and newer). Alpine (musl) is not supported, because a static musl binary cannot load plugins. On a platform with no prebuilt binary, use `cargo install --git https://github.com/bddkit/bddkit`.

## Upgrading

`bddkit upgrade` replaces the binary with a newer release. When the new release speaks a different plugin ABI, it also moves every plugin bddkit installed to a release built for that ABI. Either everything changes or nothing does. It only replaces a binary that `install.sh` or `install.ps1` put there (they record it in `install.json` in the user data directory). A `cargo install` build, a package or a container image is refused with the right alternative.

```sh
bddkit upgrade --check          # the plan: what would change, changing nothing
bddkit upgrade                  # to the latest release (asks first; --yes where there is no terminal)
bddkit upgrade --version 0.4.1  # a given release, older ones included
bddkit upgrade --rollback       # the previous binary and lock files, back
bddkit upgrade --check --json   # the plan as one JSON object, for a program
bddkit upgrade --rollback --check --json  # what a rollback would restore
```

Before anything is replaced, the new release is downloaded, checksummed and asked for its version and plugin ABI. Each new plugin version is installed beside the old one and loaded by the NEW binary. A new bddkit may still load plugins built for earlier ABIs and reports this in its `version --json` (`plugin_abi_min`). An installed plugin is moved to its newest release within that range and stays put when it is already there. A plugin with no release within the range stops the upgrade. `--force` goes ahead and leaves that plugin as it is; the new bddkit then refuses the plugin at load (exit 2, "built for ABI version N, newer than the M this bddkit speaks" or "older than the M this bddkit still loads") until a release for the new ABI exists and is installed. Hand-written lock entries and everything in a project layer (`.bddkit/` in your repository) are listed, never changed.

Nothing is deleted, so `--rollback` can restore it all. If the new binary will not start, the previous one is kept as `previous/bddkit` in the user data directory, and `previous/bddkit upgrade --rollback` does the same. Rollback puts the lock files back exactly as they were before the upgrade, so a `plugin install` or `update` made since then is undone too. When a config is found (`--config`, `$BDDKIT_CONFIG` or `./bddkit.yaml`), `upgrade` also asks the new binary which plugins that suite needs and no lock file has, and installs them into the user layer with the others. One with no release within the range stops the upgrade like an installed one. A config that does not load, or a new binary that cannot answer, adds a warning and nothing else.

When the binary is already the latest release (or ahead of it), `bddkit upgrade` still moves every plugin it installed to its newest release within the plugin ABI this binary loads. It does so in the same transaction and with the same backups, so `--rollback` restores it. A plugin never moves backwards. One with no release in range stays where it is and is listed. With nothing to move, no backup is made, so the rollback of an earlier upgrade stays available. When something does move, the backup replaces the earlier one, and `--rollback` then undoes only this plugins-only upgrade. `--version <the installed one>` is a pin and changes nothing.

`--json` (on `upgrade`, `upgrade --check`, `upgrade --rollback` and `upgrade --rollback --check`) makes stdout one JSON object and nothing else, whatever the outcome. It never asks, so a real upgrade needs `--yes`. Exit codes are those of the text output, and the error text still goes to stderr. The fields:

- `action`: `upgrade` or `rollback`.
- `check`.
- `changed`: this run wrote something.
- `core`: `{from, to}`, absent when the binary stays.
- `plugins`: `{name, from, to, layer}`. A `null` side is a plugin that was not there: one the suite needs, or one a rollback removes.
- `left`: hand-written and project-layer entries, listed and never changed.
- `refusals`: `{what, reason, command}`. A refusal is a binary the installer did not put there (with the `command` that installs it properly, the only refusal that has one), a plugin with no release for the ABI, or a bin directory that is not writable.
- `error`: `{message}`, on failure, next to the plan that was made before it.

A rollback check adds `possible`. It is `false`, with the reason in `refusals`, when no upgrade is left to undo (exit `0`: it is a question, not a request). What a rollback restores is read from the record the last upgrade left in `previous/` in the user data directory, so the check and the rollback agree.

Old plugin versions stay on disk after an upgrade so that a rollback has something to go back to. `plugin remove` and `plugin update` leave a version that another lock file or a backup still points into. `bddkit plugin prune` removes the versions no lock file points into any more, including the `.before-upgrade` backups a rollback would restore, so the versions of your latest upgrade stay until the next one. `--dry-run` lists them and their size; `--yes` skips the question and is required without a terminal. `prune` looks only at the shared, user and `--bddkit-dir` data directories, never at a project layer, and nothing runs it automatically.

Nothing checks for a newer release on its own: `run` and `doctor` open no socket for it. In CI, pin the version instead of upgrading: `curl -fsSL https://raw.githubusercontent.com/bddkit/bddkit/main/install.sh | sh -s -- --version 0.5.0`, or `BDDKIT_VERSION=0.5.0`.

## The first suite: `bddkit init`

```bash
bddkit init
```

`init` asks these questions, in this order:

1. The base URL of the API under test. An empty answer means none; an answer installs the `api` plugin with the others.
2. A database: none, PostgreSQL, MySQL or MariaDB, with a DSN. Prefer an environment reference such as `${BDDKIT_DB_DSN}` over a literal password. The `db` plugin that serves it is installed with the others.
3. Which plugins of the official index to install. Nothing is ticked: arrows move, Space ticks, Enter accepts.
4. Whether the plugins are for you on this machine or vendored into `.bddkit/` for everyone with the repository.
5. Whether scenarios of different files may run at the same time: `concurrency` 8, which is safe only when every scenario brings its own data (see `<<unique()>>`), otherwise 1.
6. Whether to allow anonymous usage counts.

Every list is built without a preselected answer, so nothing is chosen that you did not choose. Ctrl-C at any question, and Esc at a list, leaves without writing anything (exit `130`). A text question has no Esc.

Then `init` writes `bddkit.yaml` (a comment above each key), `features/example.feature` (one scenario that passes without a network, with a commented-out request to your API that the report shows as a disabled step), and the missing lines of `.gitignore` (`.bddkit/*.local.yaml` and `.env.local`, only inside a git work tree). It installs the plugins one at a time, prints for each plugin group that needs a resource the `bddkit resource add …` command that declares it, and ends with the `doctor` report. A plugin that fails to install does not stop the others or undo the config. Neither does an environment reference such as `${BDDKIT_DB_DSN}` that is not exported yet: the closing `doctor` report fails on it (exit `1`) until it is. `init` never overwrites a config. When `bddkit.yaml` (or `bddkit.yml`, or the file `--config` names) exists, it refuses with exit `2` and points at `bddkit resource add` and `bddkit plugin install`, which extend a suite.

`--layer` cannot be combined with `--bddkit-dir` / `$BDDKIT_DIR`, which replaces every layer with one directory. Without a terminal (stdin or stderr is not one, or a CI system's variable is set, see [telemetry/payload.md](telemetry/payload.md)) nothing is asked and every answer is a flag. These are the same flags that skip a question in an interactive run: `--api-url <url>` or `--no-api`, `--db none|postgres|mysql|mariadb` with `--dsn <dsn>`, `--plugin <name>` (repeatable) with `--layer user|project`, `--parallel true|false` and `--telemetry true|false`. Without flags that means no API, no database, no plugins and `--parallel true`. Without `--telemetry` no `telemetry` key is written, so the decision stays with each person who runs the suite. `--dsn` without `--db`, `--db postgres|mysql|mariadb` without `--dsn`, and `--layer` without `--plugin` are refused with exit `2` instead of being ignored. Exit codes: `0` everything written and `doctor` clean, `1` written but a plugin failed to install or `doctor` found something, `2` refused or an answer missing.

The `telemetry` key `init` writes is the suite's decision about anonymous usage counts, see [telemetry/usage.md](telemetry/usage.md).
