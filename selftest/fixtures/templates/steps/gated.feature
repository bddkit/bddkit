# Called by features/inherited.feature: the requirement is the caller's.
Feature: Gated steps
  @requires(env:BDDKIT_SELFTEST_UNSET)
  Scenario: I use the gated thing
    Given set variable "a" to "b"
