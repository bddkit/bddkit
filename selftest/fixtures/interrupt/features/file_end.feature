# The file ends with the "stubborn" process running. The process writes
# `interrupt.term` when the file-end drop asks it to stop, and stays alive.
Feature: The interrupt arrives while the finished file is being cleaned up

  Scenario: only one
    Given I start the "stubborn" process running "trap 'echo term > selftest/out/interrupt.term' TERM; echo up; while :; do sleep 0.1; done # selftest-<<run_id>>"
    When I expect the next assertion to pass within "10" seconds, checking every "50" milliseconds
    Then the "stubborn" process output contains "up"
