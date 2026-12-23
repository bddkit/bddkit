# Runs the dates fixture, which uses the built-in date functions and passes.
@serial(selftest)
Feature: date and time functions

  Scenario: a suite that uses the date functions passes
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/dates/bddkit.yaml"
    Then the command exit code is 0
