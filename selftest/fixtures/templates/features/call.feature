Feature: Calls a template and fails
  Scenario: the exported secret is shown as ***
    Given I keep the password "tmpl-secret-value-77"
    Then variable "kept" should be equal to "other"
