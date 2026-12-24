# The cleanup ends the command of the first scenario, so the second one starts
# while the "stubborn" process still has its grace period.
Feature: A new instance is asked for after the interrupt

  Scenario: in flight at the signal
    Given I start the "stubborn" process running "trap 'echo term > selftest/out/interrupt.term' TERM; echo up > selftest/out/interrupt.up; while :; do sleep 0.1; done # selftest-<<run_id>>"
    When I run the command "sleep 20"

  Scenario: on an instance the file has not used
    Given I use "b" exec
    And I start the "late" process running "while :; do sleep 0.1; done # selftest-<<run_id>>"
    When I run the command "sleep 20"
