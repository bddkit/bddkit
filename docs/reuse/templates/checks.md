# What is checked at start

The names of all templates are checked on every run. A file that does not parse or a name that does not compile is exit 2. So is the same text in two places, or a template that can match a built-in step, a plugin step declared as an expression, a macro or another template. The message names both places. A name in `@exports` or `@imports` that is a parameter of the template, or its `@docstring` variable, is exit 2 too, with the `file:line` of the template, as is an empty or glob name in `@imports`.

A plugin step declared with a regular expression cannot be compared in advance. An overlap with one shows as an ambiguous step on the calling line, also before the first request.

The body of a template is checked only when a selected scenario reaches it, through a call, a macro or an include, the same way an included file is. A library of templates for a plugin that is not loaded therefore fails only the suites that call it.

`doctor` checks every body. A problem in one a scenario reaches is a failed row. In one that nothing reaches it is a `!` row: `template "…" is called by no scenario in this suite and would fail: …`. See [doctor](../../doctor.md).

## Cycles and depth

Templates, macros and includes share one limit: a cycle, or a nesting over 16 levels, is exit 2 before the first request. The message lists the whole chain with a `file:line` for every call.

## Calls by other means

`I include` of a template file is exit 2 with the call line, `call it as: Given <name>`. `I include` of an ordinary feature file from inside a template works as anywhere else, its path relative to the template file.
