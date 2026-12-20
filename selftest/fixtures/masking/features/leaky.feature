Feature: Leaks on purpose
  # Every scenario fails, and every failure would print a known secret if
  # masking were broken. Nothing here needs a network: the one command only
  # echoes two variables, and the failure it raises is part of the point.

  Scenario: a variable with a privacy word
    Given set variable "secret_pin" to "pin-secret-value-1"
    Then variable "secret_pin" should be equal to "nothing"

  Scenario: a variable with another privacy word
    Given set variable "gdpr_note" to "gdpr-note-value-2"
    Then variable "gdpr_note" should be equal to "nothing"

  Scenario: a literal secret parameter
    Given I encrypt "payload" with AES using key "literal-key-value-3" as "c"

  Scenario: two values that a command prints to its error stream
    Given set variable "secret_header" to "header-token-value-4"
    And set variable "secret_query" to "query-token-value-5"
    When I run the command "echo <<secret_header>> <<secret_query>> >&2; exit 1"
    Then the command exit code is 0

  Scenario: a secret that only the config names
    Its description quotes config-secret-value-6 too.
    Given set variable "note" to "config-secret-value-6"
    Then variable "note" should be equal to "nothing"

  Scenario: a secret that travels through a slot
    Given set variable "secret_pin" to "pin-secret-value-1"
    And set variable "copy" to "<<secret_pin>>"
    Then variable "copy" should be equal to "nothing"

  Scenario: a secret in annotations
    # The config registers this value before the scenario starts.
    # This note quotes config-secret-value-6.

    # Disabled because config-secret-value-6 is private.
    # Then variable "secret_pin" should be equal to "config-secret-value-6"
    # This step note quotes config-secret-value-6.
    Given set variable "x" to "1"
    Then variable "x" should be equal to "2"
    # Closing note quotes config-secret-value-6.

  Scenario: a secret longer than the cut inside a JSON mismatch
    # The secret is longer than DUMP_BODY (600): shortening it before masking would show a prefix.
    Given set variable "secret_blob" to "long-secret-value-8-zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    And set variable "doc" to "[1]"
    Then variable "doc" should equal JSON:
      """
      ["<<secret_blob>>"]
      """
