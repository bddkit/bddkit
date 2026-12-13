# Footguns

## `<<null>>` arrives as a real NUL byte

bddkit's SQL-NULL sentinel is `"\u{0}__bddkit_null__\u{0}"`. JSON escapes control characters, so the payload the host sends is clean ASCII. After your `serde_json` parse, however, that argument is a Rust `String` containing two literal NUL bytes, and `CString::new(arg)` on it returns `Err(NulError)`. Any string of yours that becomes a `CString` (a reply, a path, an argument to a C library) must handle it. The fixture's `out` shows the pattern: `CString::new(s).unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"NUL in reply\"}").expect("literal"))`. Deciding that `<<null>>` means something in *your* domain is your call; crashing on it is not.

## Your library is never unloaded

bddkit deliberately leaks the mapping at process exit rather than `dlclose` it. Running a thread-local destructor or an `atexit` handler after the code page is unmapped is a segfault in someone's CI, and the process is exiting anyway. bddkit also runs every plugin call on tokio's blocking-pool threads, which outlive the run. As a result, your `Drop` impls, thread-locals and `atexit` handlers may never run. Release everything that must be released (connections, child processes, temp files) in `bddkit_drop_instance`, which *is* always called.

## No group name is reserved

`api`, `srp` and `db` were resource kinds in the binary once. They are now the groups of the `bddkit-api` and `bddkit-db` plugins, and `connection` is `bddkit-db`'s deprecated word.

## A YAML tag inside an instance body does not parse

`resources.<group>` is captured through a flattened map, and serde's buffering for flattened fields cannot represent a YAML tagged value:

```yaml
resources:
  s3:
    backups:
      key: !Foo bar        # error: untagged and internally tagged enums do not support enum input
```

Anchors and aliases are fine; tags are not. Design your instance config out of plain scalars, sequences and mappings.

## `list_steps` is array-rooted

It has no place to grow a top-level field (a version marker, a capability list) without the host learning to accept both an array and an object. Everything a step needs goes in the step object, where unknown keys are already ignored.

## There is no SDK crate

Your `Manifest`, `StepSpec` and `DispatchResult` are a hand-copied mirror of the host's types in `src/plugin/abi.rs`. Nothing makes them agree; this document is the only thing preventing the two from drifting. Two consequences follow. Pin the bddkit version you tested against in your README. Prefer building JSON with `serde_json::json!` over deriving `Serialize` on a struct that only looks like the host's: a typo'd key name is then visible in the source instead of hidden behind a `#[serde(rename)]` you forgot.
