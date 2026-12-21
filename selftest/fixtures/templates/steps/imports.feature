# Called by features/imports.feature: the step fails on purpose, so the
# console shows what the template read from the caller.
Feature: Imports
  @imports(kept)
  Scenario: I check the kept password
    Then variable "kept" should be equal to "other"
