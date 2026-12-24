# Runs one after the other with the rest of the suite.
@serial(selftest)
Feature: a held assertion catches what appears late
  # Runs bddkit on selftest/fixtures/hold, where a process prints after a
  # second what the held assertion says it never prints.

  Scenario: the run fails on the held assertion
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/hold/bddkit.yaml"
    Then the command exit code is 1
    And the command output contains "of 3 s, failed on attempt"
