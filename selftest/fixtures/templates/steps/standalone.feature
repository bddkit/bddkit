# Run on its own by selftest/features/templates.feature: the row fails on
# purpose, and its secret cell must stay *** in the name and in the failure.
Feature: A template run as a test

  Scenario Outline: I sign up with password {password:secret}
    Given set variable "typed" to "<<password>>"
    And variable "typed" should be equal to "other"

    Examples:
      | password            |
      | standalone-secret-91 |
