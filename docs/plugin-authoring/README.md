# Writing a bddkit plugin

Contents:

- [first-run.md](first-run.md): running a feature file against your build
- [abi/](abi/README.md): the exports, one page each
- [rules.md](rules.md): rules only the plugin can keep, `passed | not_yet | fatal`, `concurrency`
- [installing.md](installing.md), [lock-file.md](lock-file.md), [publishing.md](publishing.md): getting a plugin to its users
- [footguns.md](footguns.md): mistakes that compile and fail at run time

This document is the complete contract. A plugin is written against it, not against bddkit's source, and nothing here requires reading the host.

## What a plugin is

A plugin is a shared library (`cdylib`) that bddkit opens with `libloading` (`dlopen`) at startup and calls over a small C ABI. It adds two things to a run: steps that testers write in `.feature` files, and a resource group. The resource group is a `resources.<group>` block in the config whose contents the host never interprets, exactly the way `resources.api` and `resources.db` work for the kinds that ship in the binary.

**There is no sandbox, and there will not be one.** A plugin runs inside the bddkit process, on the host's threads, with the host's full privileges: its file access, its network, its environment, its ability to `exit()`. `dlopen` runs the library's initialisers before bddkit has looked at a single byte of it. Installing a plugin is the same trust decision as installing any other binary on the machine. The host's checks (ABI version, manifest name, group ownership) are consistency checks, not a security boundary.

The host and the plugin exchange only JSON strings. Rust has no stable ABI, so there is no shared type between them. The contract is a documented JSON schema plus the C representation of a pointer, and nothing else. That is what makes a plugin in another language possible in principle: everything in [the ABI](abi/README.md) is JSON, and the Rust in this document is one way of producing it.

## The crate shape

```toml
# Cargo.toml
# Its own workspace root on purpose: without this, a parent workspace builds
# the plugin implicitly and `cargo clippy --all-targets` in the parent sees it.
[workspace]

[package]
name = "bddkit-s3"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
serde_json = "1.0"
```

The build produces `libbddkit_s3.so` (Linux), `libbddkit_s3.dylib` (macOS) or `bddkit_s3.dll` (Windows) in `target/<profile>/`. That file's path is what goes into the lock file ([installing.md](installing.md)). [first-run.md](first-run.md) runs a feature file against it before anything is published.

`tests/fixtures/echo-plugin/` in the bddkit repository is a complete, working plugin of about 600 lines. It has every export except `bddkit_select_instance`, the reply shapes of ABI 3 plus `scan`, the panic guard and the NUL handling. Copy it and replace the body. Two things in it are deliberately bad examples for the host's own tests: its `validate_config` refuses a `password` key by quoting the value back, and `the echo should fail quoting "…"` quotes its argument in an error. Each exists to prove the host hides what a careless plugin prints, and neither is a pattern to copy. The fixture is also what the host's own test suite runs against, so it cannot rot: a change to the ABI that the fixture does not follow turns the suite red. The group-scoped handle (`handle_scope`, `eager_init`, `deprecated`, `bddkit_select_instance`) is shown by `tests/fixtures/group-plugin/`. The reply keys `class`, `options_instance`, `output` and `global_vars` have no fixture example, so read their entries in `bddkit_dispatch`, and see `bddkit-api` below, which uses all four.

For a plugin that does real work rather than echoing its arguments back, read [`bddkit/bddkit-s3`](https://github.com/bddkit/bddkit-s3). It is an S3/MinIO plugin with 22 steps, written against this document and nothing else; no part of it required reading the host's source, which is the claim this document opens with. It shows what a skeleton cannot: validating an instance config the host is blind to, deciding where `not_yet` ends and `fatal` begins, attaching an HTTP exchange to a failure without leaking the credential inside it, and refusing a file name that arrived from a `.feature` file.

Between them, [`bddkit/bddkit-db`](https://github.com/bddkit/bddkit-db) and [`bddkit/bddkit-api`](https://github.com/bddkit/bddkit-api) use every ABI 4 addition, and are where to look for one in use. `db` holds a `shared`, group-scoped handle with `eager_init` and the deprecated word `connection`, and keeps its structured `sql` evidence out of the dump. `api` holds a `per_worker`, group-scoped handle with `bddkit_select_instance`, `bddkit_reset_scenario` and `bddkit_failure_context`. It replies with structured `http` diagnostics, `scan`, `output`, `class`, `options_instance` and `global_vars`. Both declare `expression` steps with their effects, and both send `detail` in their config replies.
