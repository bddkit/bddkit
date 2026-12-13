# Writing the lock file by hand

Writing the lock file by hand is the manual alternative to `plugin install`. It is still valid, and it is how a hand-picked build gets in:

```yaml
# .bddkit/plugins.yaml
plugin:
  - name: s3
    path: ./libbddkit_s3.so
```

- `plugin` is a list of `{name, path}`. Both are required; a missing `path` is a parse error naming the file.
- **`name` must equal the manifest's `name`.** A mismatch fails the load with both names in the message. It means the lock file points at the wrong file, and every later diagnostic would name the wrong plugin.
- `path` is absolute, or **relative to the lock file's own directory**. That is `.bddkit/`, not the project root. `./libbddkit_s3.so` in the example above resolves to `.bddkit/libbddkit_s3.so`.
- **`~` is not expanded.** A `~/plugins/libs3.so` reaches `dlopen` verbatim and fails with a confusing "no such file".
- Extra keys are ignored.

The lock file is not a single fixed path. It comes from a chain of `.bddkit/` directories, one per layer, read lowest-precedence first. The directories are in the table under "Where it goes" in [installing.md](installing.md).

Each layer is read as `plugins.yaml` then `plugins.local.yaml`, so up to six candidate files are checked per run. A later candidate overrides an earlier one entry by entry, keyed by `name`. A project lock can pin the version CI uses without losing what a developer has installed globally, and a `plugins.local.yaml` beside a committed `plugins.yaml` can point one entry at a local debug build without editing the committed file. Commit `plugins.yaml`; gitignore `plugins.local.yaml`.

The project layer is anchored to the config file's directory, not the working directory, so `bddkit run --config suites/cfg.yaml` finds the same plugins from anywhere. A missing candidate file means no plugins from that layer. That is the normal case: the shared and user layers are absent on most machines. An unset `$XDG_CONFIG_HOME`/`$HOME` (or their OS equivalents) means no user layer at all.

`--bddkit-dir <dir>` (or `$BDDKIT_DIR`; the flag wins when both are given) replaces the whole chain with exactly that one directory, and no shared, user or project layers are read. A directory that does not exist is a startup error naming the path.

This chain is machine state and does not belong in the committed test config: the config describes the system under test, and a `.so` path describes one machine.

`bddkit doctor [--config cfg.yaml] [--bddkit-dir dir]` folds this into its existing pre-run report rather than printing it separately. It adds a `directories` row per candidate file (which layer, whether it was found) and a `plugin_lock` row per resolved plugin entry (which layer it came from, whether the `.so`/`.dll` it names exists).

Then declare instances in the ordinary config, under the group name:

```yaml
paths: [features/]
resources:
  s3:
    backups:
      bucket: acme-backups
      endpoint: http://minio:9000
      options:
        polling: { timeout_secs: 30, interval_ms: 100 }
    archive:
      bucket: acme-archive
default_s3: backups
```

`options` is the one reserved key inside an instance body. The host takes it out, cascades it over the global `options`, and passes the rest through as `config`. `default_<group>` is inferred when the group declares exactly one instance and must be explicit when it declares several. A `default_<group>` naming a group the config does not declare is a startup error; that is how `default_s4` for `default_s3` gets caught.

A `resources.<group>` block that declares an instance, with no plugin serving that group, exits 2 with "no installed plugin serves the group". An empty `resources.<group>: {}` needs no plugin: `run` accepts it and `doctor` hints that the key can be removed. A loaded plugin whose group the config never mentions is fine; it is never used.

Testers then select an instance with `I use "archive" s3`, which the host builds from the loaded group names. The selection resets to `default_<group>` at every scenario boundary, and macros may call plugin steps like any other step.
