# Publishing a plugin

`plugin install` and `plugin update` expect a GitHub Releases page laid out one way, so publish yours to match.

Tag every release `v<semver>`: `v0.1.0`, never `0.1.0` or `v1`. `plugin install <name>` with no `@<version>` follows this release's redirect and reads the tag off the landing URL, so an untagged release is invisible to it.

Attach one asset per target, named `<repo-basename>-v<version>-<target>.tar.gz` (`.zip` instead of `.tar.gz` for `x86_64-pc-windows-msvc`). `<repo-basename>` is the repository's own name (`bddkit-exec` for `bddkit/bddkit-exec`), not the plugin's manifest name. The five targets, verbatim: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`. A host whose target is missing cannot install this release.

The Linux `bddkit` binaries run on glibc 2.34 or newer, and a plugin is loaded into that same process, so a Linux plugin built against a newer glibc fails to load on an older system. Build the two Linux targets with `cargo-zigbuild` and the glibc version in the target, which links against 2.34 whatever runner builds it: `cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.34` (and `aarch64-unknown-linux-gnu.2.34`; the library still lands in `target/<target>/release/`, and the asset name keeps the plain target). `scripts/glibc-floor.sh <library>` in `bddkit/bddkit` fails when a library needs more than 2.34. Alpine (musl) is not a target.

Each archive holds exactly one dynamic library for its target (`lib*.so`, `lib*.dylib`, or `*.dll`). Anything else inside it (a `LICENSE`, a `README`) is ignored, but a second library, or none, is a malformed release that `plugin install` refuses.

Attach `<asset>.sha256` beside each archive, in plain `sha256sum` output (`<hex>  <file name>`). It is checked against the download before anything is written. It comes from the same release as the archive, so it guards the download's integrity, not who built it.

Attach `bddkit-plugin.json` to every release: a one-line JSON object naming the plugin ABI the library was built for (`bddkit_abi_version`) and the groups it serves, `{"abi": 7, "groups": ["s3"]}`. Without it `install` has to download the archive to find out. The host reads only `abi`; `groups` must equal the manifest's, and a plugin's own test should check that.

`bddkit-exec`'s release workflow is a working template for all of this.

To be reachable by name rather than only by `owner/repo`, open a pull request adding one entry to `plugin-registry.yaml` in `bddkit/bddkit`, with `name` equal to your manifest's own `name`. An entry may carry `abi: {"3": 0.2.0}`, the newest release per ABI, which saves a request per install; a scheduled job keeps it current, not a hand edit. An entry also lists `groups`, the `resources.<group>` keys the plugin serves (`groups: [s3]`). That is how `bddkit plugin install` with no name, `init` and `upgrade` find the plugins a config needs without loading a library. No group may be listed by two entries, and a test of `bddkit` checks that on every change to the file. A plugin that serves a group only through `implicit_instance` still lists it, so an explicit `resources.<group>:` finds the plugin too.

`bddkit init` offers every plugin in the index as a checklist item with its `description`, so the index description is what a user reads when choosing your plugin there.
