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

A retry repeats what the assertion needs: the `api` plugin re-sends the request, the `db` plugin re-runs the query. The prefix arms exactly one assertion, the next one. A second `pass` prefix before that assertion replaces the first, and a prefix that no assertion consumed is dropped at the end of the scenario.

Assertions over variables (`variable "<name>" should …`) are not retried: nothing runs between two attempts, so the value cannot change. They fail on the first mismatch, under a polling prefix too.

When the time runs out, the step fails with the class of its last attempt: `assertion` if the service answered with the wrong state, `transport` if it stayed unreachable; see [failures.md](failures.md). In the event stream, `step_finished` of a polled step carries `attempts` and `poll: "within"`, and with evidence every failed attempt is an `attempt` event; see [evidence.md](evidence.md).

## Holding an assertion

A negative check run once, right after an asynchronous action, passes before the system has had time to do the wrong thing. A hold prefix makes the next assertion pass only if it passes on every attempt for the whole period:

```gherkin
When I request "/payments" using HTTP POST
Then I expect the next assertion to hold for 5 seconds
And I should not have "payments" with "status: duplicate"
```

| Step | Period and interval |
|---|---|
| `I expect the next assertion to hold for <seconds> seconds` | the period given, the interval from `options.polling` |
| `I expect the next assertion to hold for <seconds> seconds, checking every <milliseconds> milliseconds` | both given |

The first check runs at once, the next ones at the interval, and the last one starts no earlier than the end of the period. Both numbers must be greater than zero, and the interval must not exceed the period. There is no `eventually` form.

The first miss fails the step at once. The message says how long it held, `held 1.2 s of 5 s, failed on attempt 7: <the assertion's error>`, and the failure class is that of the failed attempt. Variables that a plugin assertion publishes are kept from the last attempt only.

- Every green run waits the whole period, so keep it short. Where the system gives a positive signal, wait for it with `within` and check the absence once after it.
- The step proves nothing about what happens after the period.
- An `api` response assertion sends the request again on every attempt, for the whole period when everything is fine. Do not hold one after a `POST` that creates something; check the effect instead: the row, the message, a `GET`.

A hold prefix and a `pass` prefix (`within` or `eventually`) armed for the same assertion are refused before the run, exit 2. A variable assertion cannot change between attempts: under a hold it passes after the full period or fails on the first check. In the event stream, `step_finished` carries `attempts` and `poll: "hold"`.
