Feature: Steps
  @exports(kept)
  Scenario: I keep the password {pw:secret}
    Given set variable "kept" to "<<pw>>"
