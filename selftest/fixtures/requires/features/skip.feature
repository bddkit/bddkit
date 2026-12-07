Feature: requires

  @requires(env:BDDKIT_SELFTEST_UNSET)
  Scenario: needs a variable
    Given set variable "a" to "1"

  Scenario: needs nothing
    Given set variable "a" to "1"
