# Steps

The core has three groups of steps. `general` holds the polling prefixes (`I expect the next assertion to pass …` and `… to hold for …`), `I sleep` and `I include`. `vars` sets variables, asserts over them, extracts from them and encrypts with AES. `debug` prints and marks evidence. Every other step belongs to a plugin: the [`api` plugin](https://github.com/bddkit/bddkit-api) adds the `api` and `srp` groups (requests, response assertions, Hawk, SRP, file attachments), the [`db` plugin](https://github.com/bddkit/bddkit-db) the `db` group, and the others of the official index their own. Which plugins a suite needs follows from its `resources:`, and `bddkit plugin install` with no name fetches them.

`bddkit steps list` prints the whole vocabulary as templates, grouped by resource, with no regex:

```console
$ bddkit steps list --no-config vars
vars:
  set variable "<name>" to "<value>" global
  set variable "<name>" to "<value>"
  variable "<name>" should not be equal to "<value>"  [assertion, negative]
  variable "<name>" should be equal to "<value>"
  ...
```

Narrow it with a positional group (`vars`, `debug` and `general` are the core's; a plugin's group such as `api`, `srp` or `db` appears once its plugin is installed) and with `--filter <text>`, a case-insensitive substring match. `-v` adds a one-line description under each step. Filtering down to one step and adding `-v` gives the help for that step, so there is no separate `describe` command:

```console
$ bddkit steps list --filter "sleep" -v
general:
  I sleep <seconds> seconds
    pauses the scenario — a last resort, an eventual assertion is usually what you want
```

A negative assertion, one that passes when something is absent or does not match, is followed by `[assertion, negative]`; `status should be 404` is not one, since it checks a value.

`--json` emits the same listing machine-readably, with the raw pattern included, and `negative` and `utility` on every step. `[--config <path>]` also loads that suite's plugins, so their steps appear under their own groups. The config is resolved the same way as `run`'s, including the `bddkit.yaml`/`bddkit.yml` default, so inside a suite directory this shows that suite's steps with no flag at all. `--no-config` skips that and always answers with builtins only, which also sidesteps a broken default config. Descriptions follow `--lang`, else `$BDDKIT_LANG`, else English; `ru` and `lv` ship with the binary, and an untranslated step falls back to English rather than to a blank line.

## Utility steps

A utility step prepares or waits and says nothing about the behaviour under test. `step_started` carries `utility: true` for it; a viewer may fold it away, but never a failure.

The built-in utility steps are `I sleep …`, `I expect the next assertion to pass …` and `… to hold for …` (the assertion after it stays visible), `set variable …`, `extract … as …`, `I encrypt … with AES …`, `I am (not) in debug mode`, `I am (not) collecting evidence`, `Show …` and `Print table:`. Variable assertions, `I include` and macro calls are not; a utility step inside a call is marked like any other.

## Describing a scenario

Write what a scenario is for as its description, the free text between the `Scenario:` line and its first step. The same goes for `Feature:`, `Background:`, `Rule:` and `Examples:`. bddkit keeps it as written, with its paragraphs and relative indentation, and puts it in the event stream and the Cucumber JSON report (`#` comment lines are left out). A description line cannot start with a step keyword (`Given`, `When`, `Then`, `And`, `But`, `*`) or `@`: Gherkin reads such a line as the next step or tag, so "And then the user…" becomes an unknown step and the run exits with `2`.

## Comments, disabled steps and sections

The event stream keeps the notes and structure written with `#` in a feature file:

1. A comment block is consecutive `#` lines with no blank line between them.
2. A block directly above a step, with no blank line between, is that step's comment.
3. A commented line is a disabled step when it starts with a step keyword of the file's language and its remaining text matches a loaded step, macro or plugin. A keyword alone is not enough: `# Then we wait for the queue` remains a comment if the registry has no such step.
4. A block directly above a disabled step is that disabled step's comment.
5. A block followed by a blank line starts a section. Its first non-empty line is the title and the remaining lines are its note; it groups the following items until the next section or the end of that scenario or Background.
6. A block after the last item, with nothing below it, is a closing section, shown by a report as an end note.

```gherkin
Scenario: refund a paid order
  The customer pays, then asks for the money back.

  # Setup
  # An order paid by card.

  Given I have "orders" with "status: paid"
  # The service needs a moment to settle the payment.
  When I request "/api/v1/orders/<<id>>/refund" using HTTP POST
  # Disabled until #123 is fixed: the status comes back as 202.
  # Then the response code is 200

  # Checks

  Then I should have "refunds" with "order_id: <<id>>"
```

Here Setup and Checks are sections; the note above the request belongs to that step, and the disabled response assertion has its reason attached. Disabled steps never run, interpolate runtime variables or count toward step numbering. Outline placeholders in disabled steps are replaced before matching; prose comments and section text stay as written. Closing annotations after an Examples table repeat only for rows from that table. Comments and sections repeat with their Background or outline row and stay at their own include level. Sections and disabled steps after a failure are still emitted among the skipped steps.

Each comment line loses its `#` and one following space; a lone `#` keeps a paragraph break, with empty lines trimmed from the block's edges. Hashes inside docstrings or table cells remain content. A block directly above a Feature, Scenario, Background, Rule or Examples keyword (or its tags) is that element's comment. The file's `# language:` directive is never comment text.

These annotations reach the event stream as `comment`, `step_disabled` and `section`, with the same secret masking as other text. JUnit and Cucumber JSON keep their existing output. `doctor` counts disabled steps and lists `file:line` locations for commented lines that start with a step keyword but match no loaded step, without failing the check. A plugin that is not loaded makes its commented steps ordinary comments.

## Rules

`Rule:` blocks are supported. A scenario inside a rule runs after the feature's own scenarios, in file order, and runs the feature's Background first and then the rule's own Background. It carries its own tags, its rule's and its feature's, so `--tag` sees all three (a row of a Scenario Outline also carries the tags written above its `Examples:` block), and a `@serial` or `@priority` tag on a rule schedules the whole file, as one on a scenario does. `I include` can name a scenario inside a rule, and an include with no name counts the scenarios inside rules toward its "exactly one".

## Quotes in step parameters

A text parameter is written in double quotes, as in `variable "token" should contain "abc"`. The value between the quotes cannot contain a double quote, and there is no escape for one: `"say \"hi\""` does not match a step.

The reason is the step syntax. Steps are declared as Cucumber Expressions, but bddkit does not use Cucumber's `{string}` parameter, which also accepts single quotes and `\"` escapes: with one quoting form a value is read the same way in every `.feature` file. Text parameters require their quotes so that a step cannot take another step's words as its value: an unquoted `the response body contains {text}` would also match `the response body contains JSON:`. Numbers and single words (`uint`, `int`, `float`, `word`, `method`) may be written with or without quotes.

A value that contains a double quote reaches a step in one of these ways:

- Through a variable. `<<name>>` is replaced after the step is matched, so the variable's value may hold any character. A value read from a response, a query result or an `extract` step can contain quotes.
- Through a doc string. Steps that end in `:` (a request body, `should contain JSON:`) take the text block below them as written.
