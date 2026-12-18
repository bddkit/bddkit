# Installing a plugin

`bddkit plugin install <name>[@<version>]` installs a plugin from the index into your `.bddkit/` chain. `owner/repo[@<version>]` installs one that is not in the index, taking its name from the manifest rather than from the argument. No version installs the latest release. The index URL is `$BDDKIT_PLUGIN_REGISTRY` (default the `bddkit/bddkit` registry file) and the GitHub base is `$BDDKIT_GITHUB_URL` (default `https://github.com`). Override either to point at a mirror, a private index, or a GitHub Enterprise instance.

`bddkit plugin update [<name>…]` moves every plugin `install` put there to its newest release built for this bddkit's ABI, or only the names given. A newer release for another ABI is reported (`up to date for ABI 3 to 5 (0.1.0): … targets plugin ABI 6, not 3 to 5`) and never installed. `--dry-run` prints what would move without moving it.

`bddkit plugin remove <name>` unregisters a plugin and deletes the files `install` put there. The exception is a release that something else still points into: another lock file of the chain (`user` and `user.local` share one library directory), or a `.before-upgrade` backup that `upgrade --rollback` would restore. That release stays, and `plugin prune` collects it once nothing points into it. `plugin update` keeps the replaced release under the same rule.

`bddkit plugin show [<name>]` lists every installed plugin. With a name, it loads that one and prints its source, path, manifest version, groups, concurrency and step count, plus any lower-precedence file it is shadowed by.

`bddkit plugin list [<query>]` browses the index, filtering case-insensitively on name or description, and marks what is already installed.

## Only releases the host can load are installed

The plugin ABI is checked at load against the range the host loads (`ABI_MIN` to `ABI_VERSION`), so a release built for an ABI outside it would be refused on every run. Each release says which ABI it targets in an asset `bddkit-plugin.json`, `{"abi": 7}` (see Publishing a plugin).

`install <name>` and `install owner/repo` (when the index lists that repository) take the release listed under the highest ABI inside the host's range in the index's `abi` map (`"7": 0.2.0`). If the map has none, they refuse and name the ABIs it does list. Only newer ones mean a newer bddkit is needed (`bddkit upgrade`); only older ones mean the plugin is not updated for this bddkit yet.

Three cases read the release's `bddkit-plugin.json` and refuse a mismatch before downloading anything: an index entry with no map, an `owner/repo` the index does not list (or an index that cannot be read), and `name@version`. For the latest release of an unlisted repository, the refusal suggests pinning, `owner/repo@<version>`. A release that publishes no such asset is downloaded and checked by the library itself (`bddkit_abi_version`). On a mismatch the new files are removed, and the lock and any installed version are left as they were. An incompatible ABI bump (one that raises `ABI_MIN`) therefore means a new plugin release; a compatible one does not.

The `abi` map is kept by the `registry-abi.yml` workflow in `bddkit/bddkit`, daily and on demand. It resolves each plugin's latest release, reads its `bddkit-plugin.json`, records the release under that ABI (older ABIs stay) and opens a pull request. A plugin release is installable by name, or as `owner/repo` for a listed repository, within a day; `name@version` and `owner/repo@version` work at once. A latest release without the asset is not recorded. An entry whose repository has only pre-releases has no latest release. It is checked (manifest ABI and `groups`) through the release its `abi` map names and is never advanced, so a newer candidate needs a hand edit of the index until a stable release exists.

## Where it goes

With no `--layer`, install picks the user layer if its directory already exists, else the shared layer if that one exists instead (a container image shipping `/etc/bddkit/`), else the user layer, creating it. A project layer is never picked automatically, so running `install` inside a suite never drops a binary into the repository tree unasked. `--layer <label>` names one of the six candidate files directly: `shared`, `shared.local`, `user`, `user.local`, `project`, `project.local`, the same labels `doctor` prints. `--layer project` is also how a suite gets its first `.bddkit/` directory. `--bddkit-dir <dir>` (or `$BDDKIT_DIR`) wins over both: every subcommand then reads and writes that one directory alone, and combining it with `--layer` is refused.

A plugin's library file is not written beside its lock entry. It goes into the data directory paired with the chosen layer, at `<data>/plugins/<repo-basename>/<version>/<library file>`. The path is keyed by the repository, not the plugin's own name, because for `owner/repo` the name is known only after the library is loaded, and on Windows a directory holding a mapped DLL cannot be renamed.

Each layer has a lock directory (where `plugins.yaml` lives, and where `bddkit doctor` looks) and a library directory (where `install` unpacks):

| Layer | Lock directory | Library directory |
|---|---|---|
| shared | Linux `/etc/bddkit/`; macOS `/Library/Application Support/bddkit/`; Windows `%ProgramData%\bddkit\` | Linux `/usr/local/lib/bddkit`; macOS `/Library/Application Support/bddkit`; Windows `%ProgramData%\bddkit` |
| user | Linux and macOS `$XDG_CONFIG_HOME/bddkit/`, else `~/.config/bddkit/`; Windows `%LOCALAPPDATA%\bddkit\` | Linux and macOS `$XDG_DATA_HOME/bddkit`, else `~/.local/share/bddkit`; Windows `%LOCALAPPDATA%\bddkit` |
| project, project.local | the nearest `.bddkit/` walking up from `<directory of the --config file>` | `.bddkit/` itself |
| override | the `--bddkit-dir` directory itself | the same directory |

Two repositories with the same basename, such as `alice/bddkit-exec` and `bob/bddkit-exec`, share `<library directory>/plugins/bddkit-exec/<version>/`. Installing the second at a version the first has overwrites it. Keep one of them per layer, or install the other with `--layer`.

A `project` entry is vendoring: `.bddkit/plugins/` is committed along with the lock file that points into it. `project.local` is the gitignored variant, for a local build that never leaves the machine.

A `plugins.yaml` that `plugin install`, `update` or `remove` writes is tool-managed. It round-trips as a parsed value, so keys the host does not know about survive, but the comments and formatting around them do not. `resource add` makes the opposite trade: it splices text to keep both.

The fields `install` writes: `version` and `source` (`owner/repo`, set for an index install too) are read back by `show` and `update`; `sha256` (of the downloaded archive) and `target` (the release triple that was installed) are written and otherwise ignored.
