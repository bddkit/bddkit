Feature: a tester asks to be shown values
  # Every step passes and nothing here needs a network or a plugin: the point
  # is what the three `debug` steps write to the event stream, with `--events`
  # and no `--evidence`. One variable is named like a secret, so its value
  # must be `***` in the stream as it is on stderr.

  Scenario: showing a variable, every variable and a table
    Given set variable "order" to "ord-7f3a91"
    And set variable "secret_pin" to "pin-secret-value-1"
    When Show "order" variable
    And Show all variables
    And Print table:
      | order        | status |
      | <<order>>    | paid   |
