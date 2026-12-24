# Rules for a plugin

## Four rules only you can keep

The host cannot check any of these. Breaking one causes undefined behaviour or a corrupted test report.

### Wrap every export in `catch_unwind`, including the argument decoding

Unwinding across an FFI boundary is undefined behaviour. Note where the guard starts:

```rust
fn guard(kind: &str, body: impl FnOnce() -> String) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(reply) => out(reply),
        Err(_) => out(match kind {
            "dispatch" => r#"{"status":"fatal","error":"the plugin panicked"}"#.to_string(),
            _ => r#"{"ok":false,"error":"the plugin panicked"}"#.to_string(),
        }),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bddkit_validate_config(request: *const c_char) -> *mut c_char {
    guard("envelope", move || {
        let raw = input(request);   // INSIDE the guard, on purpose
        …
    })
}
```

Writing `guard("envelope", input(request), |raw| …)` would evaluate `input(request)` *before* entering the guard, and the export would then be exactly as panic-free as that one helper. The same applies to whatever produces the final string. In the fixture, `out` runs outside the guard and is safe there only because it provably cannot panic: `CString::new` returns a `Result` and the fallback literal has no interior NUL. Anything added to such a helper has to preserve that property.

Guard the trivial exports too. "Every export is guarded" is an invariant a reader can check in one pass; "this one happens to be safe" is a judgement every future edit has to make again.

### Free your own strings in `bddkit_free_string`

A string allocated by your crate's allocator must be released by your crate's allocator. The host and the plugin can be built with different allocators, different `std` versions, even different compilers. Freeing plugin memory with the host allocator is undefined behaviour.

### Never print to stdout

bddkit composes a whole feature file's output into one string and writes it with a single `print!`, so that parallel workers cannot interleave. A line your plugin prints lands in the middle of another file's failure dump, attributed to the wrong test. Return `diagnostics` instead. They end up inside the dump, attached to the step that produced them.

stderr is for tracing while someone is debugging, and the way to reach it is the reply's `output`, not a `write` of your own. bddkit's own debug steps print to stderr because it is outside the per-file dump, and `output` gives you the same print, masked and rendered as theirs, in one write. Return `output` only when the request's `debug` is true, unless the step exists to print. Two workers' blocks may still arrive in either order, so tell your users to set `concurrency: 1` when they turn debugging on. What you write to stderr yourself is neither masked nor kept apart from other workers' lines, and nothing there ends up in the test report.

### `create_dir_all(artifacts_dir)` before writing into it

The host allocates a fresh unique path per dispatch but does not create the directory, because most dispatches write nothing and a `mkdir` per step for the rare case is waste. `workspace_dir` is the exception: the host creates that one before handing it over, because it is one directory per feature file rather than a fresh one per dispatch, and several writers share it. Do not `create_dir_all` it and do not delete it.

## `passed | not_yet | fatal`

- `passed`: the step succeeded. `vars` are published. `diagnostics` are not shown on the console, and reach the event stream only under `--evidence`.
- `fatal`: the step failed and retrying cannot help. The scenario fails with `error`, and the dump appends the diagnostics.
- `not_yet`: *one fresh observation says the condition is not met yet.* Only an assertion may answer this. An action that answers `not_yet` fails the scenario with "a plugin action answered not_yet, which only an assertion may do".

### Never sleep inside a plugin

`not_yet` means "I looked, just now, and it was not there". The host owns the retry loop, the interval and the timeout. The tester arms them with `I expect the next assertion to pass within 30 seconds, checking every 500 milliseconds`, and the `options.polling` cascade configures them. A plugin that sleeps burns the host's budget from inside and makes the timeout mean nothing.

Every attempt is a full `bddkit_dispatch` with a fresh `artifacts_dir`. Re-observe: query again, fetch again, list the bucket again. The first answer may be the saved one, never a cached second.

The tester can also ask that an assertion keep passing: `I expect the next assertion to hold for 5 seconds`. The host then dispatches again after a `passed` reply too, fails on the first `not_yet` or `fatal`, and publishes `vars` and `global_vars` from the last `passed` reply only. A plugin needs no change: look again on every dispatch.

Without an armed `pass` modifier there is no second attempt after a `not_yet`, and it is a failure. That is deliberate: an assertion is not implicitly eventual, and the tester opts in per step.

### Send an `error` with every `not_yet` and every `fatal`

The `error` is optional in the schema, and without it the host substitutes "the plugin reported a failure with no message" rather than losing the failure. That message is what the tester reads when the poll finally times out, so make it say what was observed: `"the bucket holds 2 objects, expected 3"`, not `"failed"`.

## `concurrency`

bddkit runs feature files in parallel (`concurrency: 8` by default), and the manifest's `concurrency` is what the host promises about your handles. It is not a request for a thread count.

- `shared` (the default): one instance serves the whole run, and the host may call that one handle from several workers at the same time. In Rust that usually means a `Mutex` around your instance table and around anything mutable inside an instance.
- `per_worker`: the host never calls one handle from two workers at once. This host keeps that promise by giving you one instance per feature file, created lazily on that file's first step of yours and dropped when the file ends. That is stricter than the mode demands (a file runs on one worker and its scenarios are sequential), and it may later become one instance per worker, with no ABI change and no manifest change. Do not depend on an instance outliving the file that created it, and do not expect two files to share one. State you accumulate is per file, and several instances are alive at once whenever the run is parallel.

The value set is closed: an unknown `concurrency` string fails the manifest parse. A new scheduling mode arrives with an `ABI_MIN` bump (an incompatible change), not with a tolerant parse, so that a mode the host does not implement can never be silently degraded into one it does.

A plugin that cannot be shared declares `per_worker` and then runs at any concurrency; its users do not need to set `concurrency: 1`. That is also the mode for per-scenario state, as `bddkit_reset_scenario` above spells out.
