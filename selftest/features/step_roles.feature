# Writes selftest/out like the other features, so they run one after the other.
@serial(selftest)
Feature: the stream says what a step is and how often it was polled
  # Runs bddkit on selftest/fixtures/polling, whose one assertion polls a
  # process until it times out, and reads the steps back from the stream.

  Scenario: a role on every step and the attempts of the polled one, without evidence
    When I run the command "rm -rf selftest/out && mkdir -p selftest/out && ${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/polling/bddkit.yaml --events selftest/out/events.ndjson"
    Then the command exit code is 1
    When I run the command "jq -r -f selftest/fixtures/polling/roles.jq selftest/out/events.ndjson | tr '\n' '|'"
    Then the command output contains "0 action|1 action utility|2 assertion|2 within true|"

  Scenario: a utility step is marked and a business step is not
    When I run the command "rm -rf selftest/out && mkdir -p selftest/out && ${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/utility/bddkit.yaml --events selftest/out/events.ndjson"
    Then the command exit code is 0
    When I run the command "jq -r -f selftest/fixtures/utility/utility.jq selftest/out/events.ndjson | tr '\n' '|'"
    Then the command output contains "set|I|"
    And the command output does not contain "variable|"

  Scenario: steps list says which built-ins are utility
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} steps list --no-config --json | jq -r -f selftest/fixtures/utility/steps.jq | tr '\n' '|'"
    Then the command output contains "I true|"
    And the command output contains "variable false|"

  Scenario: a step the exec plugin declares utility is marked in the stream and the other is not
    When I run the command "rm -rf selftest/out && mkdir -p selftest/out && ${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/plugin_utility/bddkit.yaml --events selftest/out/events.ndjson"
    Then the command exit code is 0
    When I run the command "jq -r -f selftest/fixtures/plugin_utility/utility.jq selftest/out/events.ndjson | tr '\n' '|'"
    Then the command output contains "the command environment|"
    And the command output does not contain "I run"

  Scenario: steps list says which exec steps are utility
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} steps list --json --config selftest/fixtures/plugin_utility/bddkit.yaml | jq -r -f selftest/fixtures/plugin_utility/steps.jq | tr '\n' '|'"
    Then the command output contains "the command environment true|"
    And the command output contains "I run the false|"
