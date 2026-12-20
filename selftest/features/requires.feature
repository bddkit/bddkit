# Writes selftest/out like the other features, so they run one after the other.
@serial(selftest)
Feature: A scenario whose requirement is not met is skipped, and every output says why

  Scenario: the reason is in the console, JUnit, Cucumber JSON and the stream
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/requires/bddkit.yaml --junit selftest/out/requires.xml --cucumber-json selftest/out/requires.json --events selftest/out/requires.ndjson"
    Then the command exit code is 0
    And the command output contains "skip.feature:4 › needs a variable: requires env BDDKIT_SELFTEST_UNSET (not set)"
    And the command output contains "scenarios: 1, failed: 0, skipped: 1"
    When I run the command "grep '<skipped message=' selftest/out/requires.xml"
    Then the command output contains "requires env BDDKIT_SELFTEST_UNSET (not set)"
    When I run the command "grep -c '\"status\": \"skipped\"' selftest/out/requires.json"
    Then the command output contains "2"
    When I run the command "grep scenario_skipped selftest/out/requires.ndjson"
    Then the command output contains "requires env BDDKIT_SELFTEST_UNSET (not set)"

  Scenario: fail_on_skip refuses the run and names what is missing
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/requires/bddkit.yaml --fail-on-skip"
    Then the command exit code is 2
    And the command error output contains "SKIP requires env BDDKIT_SELFTEST_UNSET (not set)"

  Scenario: list and doctor say what would be skipped before the run
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} list --config selftest/fixtures/requires/bddkit.yaml"
    Then the command exit code is 0
    And the command output contains "needs a variable  (skip: requires env BDDKIT_SELFTEST_UNSET (not set))"
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} doctor --config selftest/fixtures/requires/bddkit.yaml"
    Then the command exit code is 0
    And the command output contains "requires env BDDKIT_SELFTEST_UNSET"
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} doctor --config selftest/fixtures/requires/bddkit.yaml --fail-on-skip"
    Then the command exit code is 1

  Scenario: a requirement inherited from a template names the call in the console and JUnit
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml selftest/fixtures/templates/features/inherited.feature --junit selftest/out/inherited.xml"
    Then the command exit code is 0
    And the command output contains "(not set) via "
    And the command output contains "I use the gated thing"
    And the command output contains ", selftest/fixtures/templates/features/inherited.feature:3"
    When I run the command "grep '<skipped message=' selftest/out/inherited.xml"
    Then the command output contains "via &quot;I use the gated thing&quot;, selftest/fixtures/templates/features/inherited.feature:3"
