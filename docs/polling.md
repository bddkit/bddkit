# Eventual assertions

An asynchronous system reaches the expected state some time after the request that caused it. A polling prefix makes the next assertion retry until it holds or the time runs out:

```gherkin
When I request "/api/v1/companies" using HTTP POST
Then I expect the next assertion to pass within 10 seconds
And I should have "accounts" with "balance: 75"
```

| Step | Timeout and interval |
|---|---|
| `I expect the next assertion to pass eventually` | from `options.polling` |
| `I expect the next assertion to pass within <seconds> seconds` | the timeout given, the interval from `options.polling` |
| `I expect the next assertion to pass within <seconds> seconds, checking every <milliseconds> milliseconds` | both given |

Both numbers must be greater than zero, and the interval must not exceed the timeout. `options.polling.timeout_secs` and `options.polling.interval_ms` are set for the whole suite and can be overridden per resource under that resource's `options`; see [configuration/options.md](configuration/options.md).

A retry repeats what the assertion needs: the `api` plugin re-sends the request, the `db` plugin re-runs the query. The prefix arms exactly one assertion, the next one. A second prefix before that assertion replaces the first, and a prefix that no assertion consumed is dropped at the end of the scenario.

Assertions over variables (`variable "<name>" should …`) are not retried: nothing runs between two attempts, so the value cannot change. They fail on the first mismatch, under a polling prefix too.

When the time runs out, the step fails with the class of its last attempt: `assertion` if the service answered with the wrong state, `transport` if it stayed unreachable; see [failures.md](failures.md). In the event stream, `step_finished` of a polled step carries `attempts` and `poll: "within"`, and with evidence every failed attempt is an `attempt` event; see [evidence.md](evidence.md).
