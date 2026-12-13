# Running a suite against your build

This walkthrough runs a feature file against a plugin you have just built, without publishing or installing it. The example uses the `echo` fixture from this repository; replace the names with your plugin's.

## 1. Build the library

```bash
cd tests/fixtures/echo-plugin
cargo build
```

The library is `target/debug/libecho_plugin.so` (`.dylib` on macOS, `echo_plugin.dll` on Windows).

## 2. Make a scratch suite

```
scratch/
  .bddkit/plugins.yaml
  bddkit.yaml
  features/echo.feature
```

`.bddkit/plugins.yaml` points at the build. `name` is the manifest's `name`; use an absolute path, since a relative one resolves against `.bddkit/`:

```yaml
plugin:
  - name: echo
    path: /abs/path/to/tests/fixtures/echo-plugin/target/debug/libecho_plugin.so
```

`bddkit.yaml` declares one instance of the plugin's group:

```yaml
concurrency: 1
paths: [features/]
resources:
  echo:
    main:
      prefix: "hello-"
```

`features/echo.feature` uses the plugin's steps:

```gherkin
Feature: the echo plugin
  Scenario: echo a value
    When I echo "world" as "greeting"
    Then variable "greeting" should be equal to "hello-world"
```

## 3. Check, then run

Run every command from `scratch/` with `--bddkit-dir .bddkit`. It reads only that directory, so plugins installed on the machine are not loaded next to your build.

```bash
bddkit steps list echo --bddkit-dir .bddkit   # the steps the plugin declares
bddkit doctor --bddkit-dir .bddkit            # load, config and step checks; --live also probes the resources
bddkit run --bddkit-dir .bddkit
```

`doctor` reports a library that does not load, a manifest `name` that differs from the lock entry, an ABI version the host does not accept, a config `bddkit_validate_config` refuses, and a step that matches nothing. The `echo` fixture needs `concurrency: 1` because it declares `shared` and exports `bddkit_reset_scenario`; [rules.md](rules.md#concurrency) explains the combination.

## 4. Change and repeat

bddkit loads the library when a command starts, so after `cargo build` the next `bddkit run` uses the new build.

To try a build inside an existing suite instead, put the same entry in that suite's `.bddkit/plugins.local.yaml` and leave out `--bddkit-dir`. The entry overrides an installed plugin with the same `name`; see [lock-file.md](lock-file.md).
