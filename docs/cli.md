# Commands

`bddkit help <command>` prints the flags of a command. The table names the document that describes each one.

| Command | What it does | Described in |
|---|---|---|
| `init` | Writes `bddkit.yaml` and an example feature, installs the chosen plugins | [install.md](install.md) |
| `run` | Runs the feature files the config selects | [running.md](running.md) |
| `list`, `list-all` | Prints the scenarios a run would run, for one config or many | [running.md](running.md) |
| `doctor` | Checks a suite without running it; `--live` also probes the resources | [doctor.md](doctor.md) |
| `steps list` | Prints every step the loaded plugins, the core, the templates and the macros understand | [steps.md](steps.md) |
| `report` | Renders an event stream as HTML or Markdown | [reports/report-command.md](reports/report-command.md) |
| `resource fields`, `resource add` | Shows what a resource's config takes; writes a resource into the config | [configuration/resources.md](configuration/resources.md) |
| `plugin list`, `show`, `install`, `update`, `remove`, `prune` | Manages plugins and their lock files | [plugins.md](plugins.md), [install.md](install.md) |
| `upgrade` | Replaces bddkit and its plugins with another release, with a rollback | [install.md](install.md) |
| `telemetry status`, `show`, `on`, `off` | Anonymous usage counts | [telemetry/usage.md](telemetry/usage.md) |
| `version` | Prints the version | |
| `ui` | Starts the local UI and MCP server, installing it on first use | [Tools beside bddkit](#tools-beside-bddkit) |

## Tools beside bddkit

`bddkit <name>` runs `bddkit-<name>` when `<name>` is not a built-in command, the way `git` and `cargo` do: first from the directory of the running `bddkit`, then from `PATH`. The arguments pass through unchanged, the tool's exit code is the command's, and the tool gets `BDDKIT_BIN` (the path of the `bddkit` that launched it) and `BDDKIT_VERSION`. Built-in names are never looked up, and telemetry does not count an external command.

One name is special. `bddkit ui` without `bddkit-ui` installed says that the local UI is a closed-source product under a licence agreement (EULA) that it shows on its first start, and asks `Install it? [y/N]`. On yes it downloads the latest release of `bddkit/bddkit-ui-releases` for your platform, checks its `.sha256`, puts `bddkit-ui` next to `bddkit` and runs it with your arguments. It asks only in an interactive terminal (stdin and stderr are terminals and no CI variable is set); otherwise it says to run `bddkit ui` in one and exits with `2`. An answer of no, a checksum mismatch, or a platform without a build also exits with `2`.
