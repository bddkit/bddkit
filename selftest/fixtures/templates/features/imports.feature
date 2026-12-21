Feature: A template reads a secret of the caller
  Scenario: the imported secret is shown as ***
    Given I keep the password "imported-secret-value-58"
    Then I check the kept password
