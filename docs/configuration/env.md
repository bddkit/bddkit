# Environment and `.env` layers

`${VAR}` expands docker-compose style (`:-`, `:?`, `:+` and friends) from the real environment and a `.env` / `.env.local` / `.env.<APP_ENV>` layer stack next to the config. `${BDDKIT_CONFIG_DIR}` is always defined and nobody sets it. It holds the absolute folder of the config file, with forward slashes on Windows too, and it wins over a variable of that name in the environment or a `.env` file. It exists in the config text only: a `.env` file does its own `${…}` substitution and does not know it.

The environment is the first of these that is set: `--env`, the process's `APP_ENV`, `APP_ENV` in the base `.env`, then `dev`. It picks the `.env.<name>` layers. `${APP_ENV}` in the config is that same value, the `dev` default included, and nothing replaces it: not the process environment, not a `.env` file. A `.env` file does its own `${…}` substitution and does not know the resolved `APP_ENV`: it sees the process value or nothing. `bddkit doctor`, the `app_env` of the event stream and the layers that were read therefore name the same environment. The process environment of plugins is unchanged, so an `exec` resource that needs the name passes it on: `env: {APP_ENV: "${APP_ENV}"}`. `@requires(env:APP_ENV)` is met whenever the resolved name is not empty, the `dev` default included.

With one resource of a group its `default_<group>` is inferred; with several it must be explicit. `options` set at the root cascades into every resource and can be overridden per resource. The keys a resource takes are its plugin's, see `bddkit resource fields`; a plugin that is not installed makes its group an error that names `bddkit plugin install`.

An `exec` command runs in the feature file's own workspace, not in the repository. To call a script you keep next to the config, pass the config's folder to the command (`python "$SUITE_DIR/scripts/seed.py"`, `%SUITE_DIR%` under cmd). Double quotes are safe here, also for a folder with `'` in its name. A folder name holding `"` (or `\` outside Windows) cannot be written this way:

```yaml
resources:
  exec:
    app:
      env:
        SUITE_DIR: "${BDDKIT_CONFIG_DIR}"
```

A git worktree has the tracked `.env` and `.env.<APP_ENV>`, but not the git-ignored `*.local` layers, where credentials usually live. `--env-local-from <dir>` (on `run`, `doctor`, `list`, `list-all` and `resource add`) or `BDDKIT_ENV_LOCAL_FROM` (for every command that loads a config) reads those two layers from another checkout.

`<dir>` is the root of that checkout. Inside it, bddkit looks at the config's folder taken relative to the working directory: `bddkit run --config services/api/bddkit.yaml --env-local-from ../main` reads `../main/services/api/.env.local` and `../main/services/api/.env.<APP_ENV>.local`. The `*.local` files next to the config are then ignored, while `.env` and `.env.<APP_ENV>` are still read from there (under `APP_ENV=local` the latter is `.env.local`, so it comes from `<dir>`). A `*.local` file that is missing under `<dir>` is skipped.

The flag beats the variable, and an empty variable is unset. The variable is read from the real environment only (never from a `.env` layer), and there is no config key. A `<dir>` that is not a directory is an error, and so is a config outside the working directory while the option is set. `env_layers` in `doctor --json` and in the event stream names the files by the path they were read from.
