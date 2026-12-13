# Design notes

## Why not cucumber-rs

Three axes diverge. In cucumber-rs, steps register at compile time via proc-macros; here they load from YAML at run time. Its `World` is recreated per scenario; here variables are file-scoped. Its concurrency is a flat pool over scenarios; here it is chains of files. Working around all three would keep only its run loop and would break its step diagnostics, which are the part bddkit wants to strengthen. The `gherkin` crate underneath it is reused directly.

## Why no transactional rollback

The service under test reads over its own connection and would never see uncommitted rows, so rolling back per scenario would break any test where a step writes and the API reads. Isolation comes from unique data instead.

## Where this is going

The core ships no resource kind. Every key under `resources:` is a capability group a plugin serves, among them the HTTP API's `api` and `srp` and the databases' `db`, so reaching an object store or a mailbox is the same move as reaching a second database. The seams that made that possible were there from the start: options cascade per instance, `I use "<name>" <kind>` is one step shape, and dispatch returns `passed | not yet | fatal`, so eventual assertions work without knowing what they retry. `bddkit plugin install <name>` fetches one from the index into your `.bddkit/` chain; see [../plugin-authoring/installing.md](../plugin-authoring/installing.md).
