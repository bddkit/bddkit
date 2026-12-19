---
paths:
  - "src/macros.rs"
  - "src/include.rs"
  - "src/annotate.rs"
  - "src/validate.rs"
  - "src/validate/**"
  - "src/feature.rs"
  - "tests/macros/**"
---

# Macros, includes, disabled steps

Loaded on demand; the root `CLAUDE.md` holds the invariants that apply everywhere.

- **A disabled step is decided by the loaded registry.** A plugin that is not loaded turns its commented steps into ordinary comments. `annotate::resolve` is the one classifier shared by `run`, `I include` and `doctor`; it matches after outline substitution and never interpolates or executes a disabled step. Background, rule Background and include annotations stay at their own execution level, and annotations after a failure still reach the stream.
- **`I include` isolates variables via a full `VarStack` swap, not a pushed frame like macros.** The caller's globals must be invisible inside the included scenario, since file-level variables are a property of the file being run, not of every code path it can reach — a full swap (build a fresh `VarStack` at include entry, restore the original at exit) is the only way to guarantee that. The include path is a compile-time literal, resolved relative to the file the step is written in. All validation lives in the shared `validate::check` path both `run` and `doctor` call, so `doctor` needed no new stage for include-specific checks.
- **Macros and includes are one static call graph (`src/validate/call_graph.rs`).** `Chain::enter` is the only place a cycle (checked first) or a nesting over `MAX_DEPTH` (16, shared with the runner's `depth >=` checks) is decided, over any mix of calls, and the error names every hop with `file:line`. Two walks feed it: `Registry::walk_macro` (every macro as a root at registry build, so a mixed cycle is exit 2 in `run` and the `macros` row of `doctor`; an `I include` in a macro body resolves against the macro's own file) and `validate::check_include_call` (every include in a feature, descending into a macro called from an included body). A macro called straight from a feature step needs no walk: its own root already covered it. A template is the third kind: `Node::Template`, `Registry::walk_template` (graph only, from a macro root) and `validate::check_template_call` (full check, from a call a selected scenario reaches). A new kind of call is a new `Node` and a new arm in those walks, never another counter.
- **Step templates (`src/templates.rs`, #363) are the registry's third kind of step, and their bodies are checked only where something reaches them.** `TemplateCatalog::load` walks the `templates` folders (a missing one is recorded, not an error; a file found twice counts once, by real path), parses every name through `expression::compile(name, "any")` and keeps the scenario unexpanded: a template file has no Outline expansion, `<x>` is text. Names are checked at registry build (`steps/template_check.rs`: builtin, plugin expression, macro, template; a plugin `pattern` is left to `find`'s ambiguity). A body is validated by `validate::check_template_call` when a selected step reaches the template (directly, through a macro via `Registry::templates_called_by`, through an include or another template) and by `doctor` for the rest, as a `!` row. `runner/template_call.rs` runs a call like `run_include`: a fresh `VarStack` with the shared redactor, parameters bound as variables, Background then body through `run_included_steps` with the template's file as the source, and only `@exports` come back, with `VarStack::is_secret` carried across. The overlap of `templates` and `paths` (`templates::overlap`, by real path) is part of `suite::build_registry`, so `run` exits 2 and `doctor` shows the registry row failed.

## Macros (declarative domain steps)

YAML files listed under `macro_paths` declare domain steps (`I login as user "..."`) without a rebuild. Matching is transparent — a step is a built-in or a macro, the caller can't tell. Macros take scalar parameters, run in isolated frames that publish results through named/glob `exports`, and may nest up to depth 16 (one limit with includes, see above). Conflicts and cycles are caught at startup validation (exit 2). Macro call tables/docstrings and loops are intentionally out of scope. Templates are Cucumber Expressions with typed parameters — see the step-declarations gotcha.
