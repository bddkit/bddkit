# Resources

Every key under `resources:` is a group served by a plugin, `api`, `srp` and `db` included. A plugin is a shared library bddkit loads at startup. Reaching an object store, a queue or a mailbox therefore works the same way as reaching a second database:

```yaml
resources:
  api:
    review: { base_url: http://review.local }
  s3:                       # served by a plugin, not by bddkit itself
    backups:
      bucket: acme-backups
      endpoint: http://minio:9000
    archive:
      bucket: acme-archive
default_s3: backups
```

The plugin brings its own steps, which read like any other step. A tester cannot tell a built-in from a plugin step, and a macro can call one. Instances are selected the same way as an API or a connection:

```gherkin
Given I use "archive" s3
When I upload file "report.pdf"
```

The selection resets to `default_<group>` at every scenario boundary, like the plugins' other per-scenario state. With one instance in a group its `default_<group>` is inferred; with several it must be spelled out.

## What a resource's config takes

`bddkit resource fields` prints the keys each group of `resources` entries accepts: which key is mandatory, what value it takes, and what it is for. The core serves no group itself, so the listing consists of the installed plugins' groups:

```console
$ bddkit resource fields api --config suite.yaml
api:
  base_url          string    required  root URL every request is resolved against
  timeout_secs      number              per-request timeout in seconds (default 20)
  default_headers   nonscalar           headers sent with every request until a scenario replaces them
  ...
```

The type column tells whether a field can be set with a flag: `string`, `boolean` and `number` can. A `nonscalar` field (a map or a list) is set with `resource add --json`. A plugin's group is described by the plugin itself, and a field whose manifest declares no type is a string.

Narrow it with a positional group (`api`, `srp`, `db`, or another plugin's). `[--config <path>]` also loads that suite's plugins, so the groups they serve are described too, by the plugins themselves, since only a plugin knows what its own group takes. The config is resolved the same way as for `steps list`, `bddkit.yaml`/`bddkit.yml` default included, with `--no-config` as the same escape hatch. A plugin whose manifest describes nothing says so and is not an error. `--json` emits the same listing machine-readably.

## `bddkit resource add`

```
bddkit resource add <group> <name> [--config <path>] [--env <name>] [--env-local-from <dir>] [--json '{...}'] [--no-check] [--<field> <value>]...
```

```console
$ bddkit resource add api staging --config suite.yaml --base_url http://staging.local --timeout_secs 5
$ bddkit resource add s3 main --config suite.yaml --no-check --bucket photos --endpoint https://s3.local
```

The command writes one new resource into the config's YAML and reports whether it happened. `--config` is resolved the same way as for `run` (`$BDDKIT_CONFIG`, else `./bddkit.yaml`/`./bddkit.yml`). If no config is found, the command refuses with exit 1, like any other check it makes, never exit 2.

A `--<field> <value>` becomes a body key. The value always arrives as a string, and the group's own field table (the plugin's manifest) converts it: `timeout_secs` becomes a YAML number, and a field the table calls a map or a list refuses the flag and names `--json` instead. `--json '{...}'` supplies the whole body at once and is applied first. Any `--<field>` on the same command line then overrides that key, one key at a time, and leaves the rest of the JSON body untouched. A name the group's table does not know is refused, not silently added.

The command's own flags (`--config`, `--env`, `--env-local-from`, `--json`, `--no-check`) must be typed before any `--<field>` value. clap treats everything after the first flag it does not itself recognize as more field arguments, so one of these flags typed later would vanish into the resource body or be rejected as an unknown field.

Before writing anything, the command assembles the exact prospective file text, re-parses it and runs the checks `doctor` makes about a config and its resources. The suite's feature files, steps, macros and scheduling tags are deliberately not checked, since a broken `.feature` elsewhere is no reason to refuse a resource. A `${VAR}` placeholder in a value is written out literally and only *expanded* for that check. By default the command also runs the live probe that `doctor --live` runs, against this one new resource. `--no-check` skips only that probe; the shape validation still happens.

A resource that already exists under that name is refused, not replaced, because rewriting the surrounding YAML block is how hand-written comments in it get lost. Insertion only ever splices in a new block next to the existing text.

The exit code is 0 when the file was written and 1 when it was not (a malformed flag, a rejected field, a failed check, an existing resource), matching the "0, or fix something" convention of `doctor`. The command itself never answers 2, though a usage error the argument parser catches before the command starts still does.
