# Dates and times

Six functions give a step a date or a time. They differ in how long one reading of the clock is kept:

| Slot | Reading of the clock |
|---|---|
| `<<now()>>`, `<<today()>>` | One per scenario, taken at first use. `now` and `today` share it, and so do the included scenarios, macros and templates the scenario calls. |
| `<<live_now()>>`, `<<live_today()>>` | A new one at every occurrence. |
| `<<run_now()>>`, `<<run_today()>>` | One per run: its start, the `started_at_unix_ms` of `run_started` in the [event stream](reports/event-stream.md). |

`today` is `now` with another default format and shifts in days only. It is not cut to midnight, so `<<today(unix)>>` is the same number as `<<now(unix)>>`.

A name without parentheses, such as `<<now>>`, is an ordinary variable.

## Arguments

All six take up to three arguments, in any order and told apart by their form:

| Argument | Form | Example |
|---|---|---|
| Shift | a sign, a number and a unit: `d` for days, `h` for hours, `m` for minutes; `today` takes `d` only | `+14d`, `-2h`, `+30m` |
| Format | a name from the table below | `unix` |
| Offset | a sign, hours and minutes | `+03:00`, `-05:30` |

Arguments are written out. A `<<variable>>` among them is refused. In a feature file an outline `<placeholder>` works, because it is replaced when the file is read; a template file has no outline expansion.

```gherkin
Given set variable "due" to "<<today(+14d)>>"
And set variable "expires" to "<<now(+2h, rfc3339, +03:00)>>"
```

| Format | Value | Note |
|---|---|---|
| `rfc3339` | `2026-11-27T17:49:03Z` | default of `now` |
| `rfc3339_ms` | `2026-11-27T17:49:03.042Z` | |
| `date` | `2026-11-27` | default of `today` |
| `unix` | `1795801743` | seconds; the offset is ignored |
| `unix_ms` | `1795801743042` | the offset is ignored |
| `http` | `Fri, 27 Nov 2026 17:49:03 GMT` | always GMT; the offset is ignored |
| `time` | `17:49:03` | |

Without an offset the value is in UTC. With one, the time and the date are those at that offset, and `rfc3339` ends in it instead of `Z`. There are no named time zones and no custom patterns.

The `datetime()` function of a [JSON path](variables.md#json-paths-over-a-variable) reads `rfc3339` and `rfc3339_ms`, and takes a date such as `<<today()>>` in a condition as the start of that day in UTC:

```gherkin
Then the JSON node "[datetime(createdAt) >= '<<today()>>']" of variable "out" should have at least 1 elements
```

## Errors

A wrong argument is found before the first request and exits 2: an unknown format, a shift unit the function does not take, a malformed offset, two arguments of one kind, or a result outside the years 0000 to 9999. An `Examples` cell of a template file and the `with:` table of an include are checked too. A doc string that a plugin step takes as written is not checked, because it is never filled.

The arguments of a step are filled once, before it runs, so a `live_` value stays the same across the attempts of an [eventual assertion](polling.md).
