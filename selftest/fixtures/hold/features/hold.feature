Feature: a state that appears after a second
  Scenario: the absence does not hold
    Given I start the "late" process running "sleep 1; echo duplicate; sleep 10"
    And I expect the next assertion to hold for "3" seconds
    Then the "late" process output does not contain "duplicate"
