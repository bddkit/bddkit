# Writes selftest/out like the other features, so they run one after the other.
@serial(selftest)
Feature: the evidence a step records
  # Runs bddkit on selftest/fixtures/polling, whose one assertion polls a
  # process until it times out, then reads the numbers back from the stream.

  Scenario: the evidence of a polled step is numbered from 1
    When I run the command "rm -rf selftest/out && mkdir -p selftest/out && ${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/polling/bddkit.yaml --events selftest/out/events.ndjson --evidence"
    Then the command exit code is 1
    When I run the command "jq -r -f selftest/fixtures/polling/attempts.jq selftest/out/events.ndjson | uniq | head -n 2 | tr '\n' '|'"
    Then the command output contains "1|2|"

  # Runs bddkit on selftest/fixtures/shown with --events and NO --evidence:
  # what the three `debug` steps printed is the only evidence in the stream.
  Scenario: a Show step and Print table: record what they printed
    When I run the command "rm -rf selftest/out && mkdir -p selftest/out && ${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/shown/bddkit.yaml --events selftest/out/events.ndjson"
    Then the command exit code is 0
    When I run the command "jq -r -f selftest/fixtures/shown/printed.jq selftest/out/events.ndjson"
    Then the command output contains "debug text order: ord-7f3a91"
    And the command output contains "debug text === All variables ===/"
    And the command output contains "secret_pin: ***"
    And the command output contains "debug text | order      | status |/| ord-7f3a91 | paid   |"
    And the command output does not contain "pin-secret-value-1"
