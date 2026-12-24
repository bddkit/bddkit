# Each scenario runs bddkit on a fixture, interrupts it once and looks for the
# processes it started. Writes selftest/out like the other features.
@serial(selftest)
Feature: No process of a plugin outlives an interrupted run

  Scenario: a step that needs a new instance during the cleanup is refused
    When I run the command "sh selftest/fixtures/interrupt/interrupt.sh late_instance up"
    Then the command output contains "exit code: 130"
    And the command output contains "left behind: 0"
    When I run the command "grep scenario_finished selftest/out/interrupt.ndjson"
    Then the command output contains "resources.exec.b: the run was interrupted, no new instance is created"

  Scenario: a file-end cleanup that has already started is waited for
    When I run the command "sh selftest/fixtures/interrupt/interrupt.sh file_end term"
    Then the command output contains "exit code: 130"
    And the command output contains "left behind: 0"
