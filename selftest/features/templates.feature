# Runs the templates fixture, whose one scenario fails on purpose, and reads
# what the console printed. It joins the serial chain like the other selftest
# features, which share selftest/out.
@serial(selftest)
Feature: a step template keeps a secret masked in the caller's output

  Scenario: a secret exported by a template is *** in the console
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml"
    Then the command exit code is 1
    And the command output contains "actual:   ***"
    And the command output does not contain "tmpl-secret-value-77"

  Scenario: a template folder inside the test paths is exit 2 before the first request
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml --templates selftest/fixtures/templates/features"
    Then the command exit code is 2
    And the command error output contains "overlap"
    And the command error output contains "run not started"

  Scenario: a secret cell of a template run on its own is *** in the row name and the failure
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml selftest/fixtures/templates/steps/standalone.feature"
    Then the command exit code is 1
    And the command output does not contain "standalone-secret-91"

  Scenario: the row name of a template run on its own shows the secret cell as ***
    When I run the command "(${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml selftest/fixtures/templates/steps/standalone.feature || true) | grep -q 'I sign up with password .\*\*\*.'"
    Then the command exit code is 0

  Scenario: a failure inside nested templates ends with one (template file:line) per call, innermost first
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml selftest/fixtures/templates/features/nested.feature --junit selftest/out/templates.xml"
    Then the command exit code is 1
    And the command output contains "(template selftest/fixtures/templates/steps/nested.feature:7)"
    And the command output contains "(template selftest/fixtures/templates/steps/nested.feature:4)"
    When I run the command "grep -c '^(template selftest/fixtures/templates/steps/nested.feature:' selftest/out/templates.xml"
    Then the command output contains "2"

  Scenario: a secret a template imports from its caller is *** in the console
    When I run the command "${BDDKIT_BIN:-target/debug/bddkit} run --config selftest/fixtures/templates/bddkit.yaml selftest/fixtures/templates/features/imports.feature"
    Then the command exit code is 1
    And the command output contains "actual:   ***"
    And the command output does not contain "imported-secret-value-58"
