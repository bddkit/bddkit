Feature: utility steps
  Scenario: a business step among utility steps
    Given set variable "a" to "1"
    And I sleep 0 seconds
    Then variable "a" should be equal to "1"
