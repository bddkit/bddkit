# Telemetry

bddkit can send anonymous usage counts. Nothing is collected until a person agrees. The counts answer five questions and nothing else:

- how many runs happen, and how many of them in CI;
- how large suites are and how long their scenarios take;
- how often a run fails or never starts;
- which official plugins suites use, with their version and ABI, and where the steps spend their time;
- which bddkit versions are still in use, and which plugin versions are in use.

The last answer shows whether teams stay on old releases. The project uses it to decide how long an old version or plugin ABI stays supported and to plan further development.

## Sending

While telemetry is on, each command writes its payload to `telemetry-last.json` in your user layer (`bddkit telemetry show` prints it), and to the file `BDDKIT_TELEMETRY_LOG` names if you set one. It then sends the payload once as `POST https://telemetry.bddkit.dev/v1/run`. The request waits at most 500 ms to connect and 1.5 s in all, DNS included, so a dead network or a broken resolver costs a command at most 1.5 s. The request is not retried, prints nothing and never changes the exit code. A run you interrupt sends nothing, and a signal while the request is out ends the command at once with its own exit code. `BDDKIT_TELEMETRY_URL` points it at a collector of your own. Turn telemetry off with `bddkit telemetry off`, `BDDKIT_TELEMETRY=0`, `DO_NOT_TRACK=1` or `telemetry: false` in `bddkit.yaml`.

## What a payload holds

A fixed list of numbers, booleans and names from bddkit's own vocabulary:

- the bddkit version, the OS and architecture;
- which CI system (only whether one of its variables is set);
- the command and its exit code, and how long it took;
- how many files, scenarios and failures a run had, and how many of those failures were of each class (`assertion`, `transport`, `db_connection`, `db_statement`, `input`, `plugin`, `reset`, `panic`);
- how long scenarios took (median, 90th percentile, longest, and how many fell under 100 ms, 1 s, 10 s and 60 s);
- which options were on (never their values);
- how many instances of which official plugin (`api`, `srp` and `db` among them);
- how many steps of each group ran and for how long.

A plugin is named only when its lock entry says it was installed from a repository of the `bddkit` owner (`bddkit plugin install` writes that; a hand-written entry says nothing). Any other plugin is counted as "other". The full list is in [payload.md](payload.md).

## What is never in it

Addresses, host names, URLs, DSNs, file paths; the names of feature files, features, scenarios, tags, resources, connections, environments, macros and private plugins; step text, variable values, request or response bodies, headers, SQL; any config value; your user name, host name, repository or git remote; error and panic messages. The payload has no identifier of any kind: nothing links two runs.

## Who decides

One boolean, off until someone answers yes, set by the first of these sources that has an opinion:

| Source | Turns it off | Turns it on |
|---|---|---|
| flag, on `run` and `doctor` | `--telemetry false` | `--telemetry true` |
| environment | `BDDKIT_TELEMETRY=0` (or `false`) | `BDDKIT_TELEMETRY=1` (or `true`) |
| environment, the cross-tool convention | `DO_NOT_TRACK=1` | |
| the suite's config | `telemetry: false` in `bddkit.yaml` | `telemetry: true` |
| the `.bddkit/` chain | `enabled: false` in `telemetry.yaml` | `enabled: true` |

`BDDKIT_TELEMETRY` beats `DO_NOT_TRACK` when both are set. An empty variable is unset, and a value of `BDDKIT_TELEMETRY` that is none of the four spellings counts as off. The suite's own key is the team's decision, its CI follows it, and it beats every `telemetry.yaml`. Among those files a later layer beats an earlier one, so `/etc/bddkit` (the shared layer) is a machine's or a CI image's default, which a person's own answer in the user layer overrides. A config that cannot be found, read or parsed means off, unless the flag or `BDDKIT_TELEMETRY` says on: a team that turned telemetry off in `bddkit.yaml` must not report a run whose config it just broke. `plugin`, `report` and `upgrade` need no config, so for them a missing config is not a reason to stay silent, but one that exists and cannot be read is.

When no source has decided, an interactive `run` or `doctor` asks once, after the summary (never in CI or without a terminal), and links to https://bddkit.dev/telemetry, which lists every field sent; telemetry stays off until someone answers.

## Commands

```bash
bddkit telemetry status             on or off, which source decided, and where a payload would go
bddkit telemetry show               the last payload recorded on this machine
bddkit telemetry off                for this user (telemetry.yaml in the user layer)
bddkit telemetry on --layer shared  for every user of this machine (/etc/bddkit)
```

`on` and `off` say so when a source above the file still decides otherwise. `bddkit doctor` has a `telemetry` row with the same wording (`off (decided by DO_NOT_TRACK)`); it is always `ok`. These commands send nothing and never ask.
