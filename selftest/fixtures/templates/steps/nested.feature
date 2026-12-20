# Called by features/nested.feature: the inner step fails on purpose, so the
# failure text must name both template calls, the innermost first.
Feature: Nested steps
  Scenario: I check the outer thing
    Given I check the inner thing

  Scenario: I check the inner thing
    Then variable "missing" should be equal to "x"
