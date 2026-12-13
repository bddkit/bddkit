# Plugins

Databases are the official [`bddkit-db`](https://github.com/bddkit/bddkit-db) plugin, which serves the `db` group on PostgreSQL, MySQL 8 and MariaDB 10.5 and later. `bddkit plugin install` with no name installs it for a config that declares `resources.db`, and `bddkit init --db` does it when it writes one. `default_db`, `--default-db` and `BDDKIT_DEFAULT_DB` select the connection. The steps, the engines and what does not carry over between them are in the plugin's README.

`bddkit plugin install <name>` fetches a plugin release and registers it in a lock file. [plugin-authoring/installing.md](plugin-authoring/installing.md) describes it together with `update`, `remove`, `show` and `list`. `bddkit plugin install` with no name reads the suite's config (`--config`, `$BDDKIT_CONFIG` or `./bddkit.yaml`) and installs into the user layer every plugin the config needs and no lock file has. It matches each non-empty `resources.<group>` to the plugin index entry that lists the group. A second run installs nothing, and a plugin with no release for this bddkit is a warning while the others are still installed. `bddkit init` does the same for the config it writes, and `run` and `doctor` name this command when a group has no plugin. A plugin used only through its defaults, with no `resources` key (`exec`, `script`), is installed by name.

Which plugins are installed is machine state, not test config, and by default does not belong in the repository with the suite: the config describes the system under test, and a path to a `.so` describes one laptop or one CI runner. The one deliberate exception is vendoring. Installing into the `project` layer commits `.bddkit/plugins/` along with the lock file that points into it, for a suite that wants to carry its own plugin build. `project.local` is the gitignored variant for a local build that never leaves the machine. Otherwise the list comes from a chain of `.bddkit/` directories, read layer by layer:

| Layer | Linux | macOS | Windows |
|---|---|---|---|
| shared | `/etc/bddkit/` | `/Library/Application Support/bddkit/` | `%ProgramData%\bddkit\` |
| user | `$XDG_CONFIG_HOME/bddkit/` or `~/.config/bddkit/` | same | `%LOCALAPPDATA%\bddkit\` |
| project | nearest `.bddkit/` walking up from the config file's directory | same | same |

Each directory is read as `plugins.yaml` then `plugins.local.yaml`. A later file overrides an earlier one entry by entry, keyed by plugin `name`. A project lock can therefore pin the plugin CI uses without losing what is installed globally, and `plugins.local.yaml` points a committed entry at a local build. Commit `plugins.yaml`, gitignore `plugins.local.yaml`.

```yaml
# .bddkit/plugins.yaml
plugin:
  - name: s3
    path: /opt/bddkit/libbddkit_s3.so
```

`--bddkit-dir <dir>` (or `$BDDKIT_DIR`, the flag wins) reads exactly that one directory instead of the chain; a directory that does not exist is an error. `bddkit doctor` prints the resolved chain, every candidate file and whether it was found, and which layer each configured plugin came from.

A plugin runs inside the bddkit process with full privileges, and there is no sandbox. Installing one is the same trust decision as installing any other binary.

To write one, read [plugin-authoring/](plugin-authoring/README.md), the complete contract. `tests/fixtures/echo-plugin/` is a minimal plugin to copy, and [`bddkit-s3`](https://github.com/bddkit/bddkit-s3) is a real one to read. It serves the `s3` group in the example in [configuration/resources.md](configuration/resources.md).

## Example suites

The HTTP API and SRP steps are the [`api` plugin](https://github.com/bddkit/bddkit-api)'s, and its example suite lives there, with its README. The database examples live with the [`db` plugin](https://github.com/bddkit/bddkit-db). `bddkit init` installs the plugins a suite needs.
