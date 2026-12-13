# bddkit

Gherkin acceptance testing for browsers, apps, APIs and the systems behind them, run by a single binary.

```gherkin
Scenario: registering a company charges the account
  Given I have "accounts" with "email: user-<<unique()>>@example.com, balance: 100"
  And the request body is:
    """
    {"account_id": "<<last_insert_id_accounts>>", "name": "Acme"}
    """
  When I request "/api/v1/companies" using HTTP POST
  Then the response code is 201
  And I expect the next assertion to pass within 10 seconds
  And I should have "accounts" with "balance: 75"
```

Plugins connect scenarios to the systems under test: HTTP APIs, databases, browsers, mobile apps, shells, object storage.

## Problems it addresses

- Errors in a suite are found before the run starts.
- A failed step shows what the scenario sent and received.
- Assertions on asynchronous systems retry until the expected state appears.
- Domain steps and plugins are added without rebuilding bddkit.
- Test data is unique per run and easy to clean up.
- Secrets are masked in everything bddkit outputs, with configurable rules.
- Results go to CI reports and a live event stream.

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/bddkit/bddkit/main/install.sh | sh
```

```powershell
irm https://raw.githubusercontent.com/bddkit/bddkit/main/install.ps1 | iex
```

## Run

```bash
bddkit init
bddkit run
```

## UI & MCP Server

```bash
bddkit ui
```

Runs a suite, shows a run live and keeps the run history, for people and AI agents.

## Documentation

- [docs/](docs/README.md): the full reference, by feature.
- [bddkit.dev](https://bddkit.dev): the reference with plugin pages.
- [docs/plugin-authoring/](docs/plugin-authoring/README.md): writing a plugin.

## License

Apache-2.0. See [LICENSE](LICENSE).
