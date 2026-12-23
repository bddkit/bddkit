# bddkit documentation

The same material, with plugin pages, is published at [bddkit.dev](https://bddkit.dev).

## Getting started

- [install.md](install.md): install, upgrade, `bddkit init`
- [cli.md](cli.md): every command and where it is described

## Configuration

- [configuration/config-file.md](configuration/config-file.md): `bddkit.yaml`, where it is found, its keys
- [configuration/options.md](configuration/options.md): config key, flag and environment variable of every option
- [configuration/env.md](configuration/env.md): `${VAR}` expansion, `.env` layers, `APP_ENV`
- [configuration/resources.md](configuration/resources.md): resource groups and instances, `bddkit resource`
- [doctor.md](doctor.md): checking a suite without running it

## Writing scenarios

- [steps.md](steps.md): the step vocabulary, utility steps, descriptions, comments, rules, quotes in parameters
- [variables.md](variables.md): variables, unique test data, cleanup, debugging
- [reuse/templates/](reuse/templates/README.md): step templates, the recommended way to reuse steps: [calls, parameters and isolation](reuse/templates/README.md), [`@docstring`](reuse/templates/docstring.md), [running a template on its own](reuse/templates/runs.md), [folders and per-environment layout](reuse/templates/layout.md), [checks at start](reuse/templates/checks.md), [listing them with `steps list`](reuse/templates/listing.md)
- [reuse/macros.md](reuse/macros.md): YAML macros, and moving a macro to a template
- [reuse/includes.md](reuse/includes.md): `I include`
- [dates.md](dates.md): `<<now()>>`, `<<today()>>`, shifts, formats and offsets
- [polling.md](polling.md): eventual assertions

## Running

- [running.md](running.md): flags, exit codes, interrupts, selecting scenarios
- [requires.md](requires.md): `@requires`, skipped rows, `fail_on_skip`, inherited requirements
- [failures.md](failures.md): failure classes
- [reports/](reports/ci.md): [JUnit and Cucumber JSON](reports/ci.md), [the event stream](reports/event-stream.md), [`bddkit report`](reports/report-command.md), [the Markdown report format](reports/markdown-format.md)
- [evidence.md](evidence.md): recording what the steps did
- [privacy.md](privacy.md): masking secrets
- [telemetry/](telemetry/usage.md): [usage counts](telemetry/usage.md) and [their payload](telemetry/payload.md)

## Extending

- [plugins.md](plugins.md): installing plugins, lock files, layers
- [plugin-authoring/](plugin-authoring/README.md): writing a plugin, the ABI, [running a suite against your build](plugin-authoring/first-run.md)
- `tests/fixtures/echo-plugin/`: a minimal plugin to copy
- `skills/bddkit/`: the Agent Skill that teaches a coding agent to use bddkit

## Design

- [design/notes.md](design/notes.md): design decisions
- [design/events-design.md](design/events-design.md): the event stream and privacy specification
- [design/module-map.md](design/module-map.md): the modules of `src/`
- `selftest/README.md`: bddkit tested by bddkit
