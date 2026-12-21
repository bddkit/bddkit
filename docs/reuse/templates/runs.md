# Running a template on its own

A template can be run as a test of the template: `bddkit run steps/auth.feature`. Each run is a synthetic call. A template without parameters runs once, and a template with `Examples` runs once per row, with the row as the arguments.

- The cells are interpolated in an empty scope, so `<<unique()>>` and `<<today(+14d)>>` work and a variable does not exist.
- The values are bound before the `Background`, which runs before the body.
- Every run starts with fresh variables, so the templates of one file never see each other's. This is an exception to the rule that variables live for a whole file.
- Nothing is returned to a caller, but a name in `@exports` that the body did not set fails the row, as it fails a call.
- The `Examples` columns must be exactly the parameters plus the `@docstring` name, whose cell is the [doc string](docstring.md), and the `@imports` names, whose cells are the [imported values](imports.md).
- A cell that is not a whole `<<…>>` slot must be of the parameter's type, and a whole slot is checked when it is bound. Either mistake is exit 2 before the first request.

A row is named after the template with the cells filled in and a `secret` cell written `***`, in the console, `list`, the reports and the event stream. In the stream, `scenario_started` carries `template: true`.

## Which templates run

A file argument runs the runnable templates and skips the rest without a message. A template is runnable when it has no parameters, doc string or imports, or when it has `Examples`. `bddkit run steps/auth.feature:LINE` on a template that is not runnable is exit 2 with the reason. A folder argument takes no templates, so `bddkit run steps/` and `bddkit run .` run tests only.

`@serial`, `@priority`, `@evidence`, other tags and `--tag` act as on any scenario. There is no caller, so the plugin instances are each group's default. A template that needs another one selects it itself, in its `Background` for example.

`doctor` checks the `Examples` rows of every template file, reached or not. Each problem is a `!` row and does not change the exit code. See [doctor](../../doctor.md).
