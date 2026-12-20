Feature: utility steps of a plugin
  Scenario: a plugin step marked utility among plugin steps that are not
    Given the command environment variable "GREETING" is "hello"
    When I run the command "echo $GREETING"
    Then the command output contains "hello"
