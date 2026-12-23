Feature: date and time functions

  Scenario: every function and format has its shape
    Given set variable "now" to "<<now()>>"
    Then variable "now" should match "^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$"
    Given set variable "today" to "<<today(+14d)>>"
    Then variable "today" should match "^\d{4}-\d\d-\d\d$"
    Given set variable "ms" to "<<live_now(+2h, rfc3339_ms, +03:00)>>"
    Then variable "ms" should match "^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}\+03:00$"
    Given set variable "unix" to "<<run_now(unix)>>/<<run_now(unix_ms)>>"
    Then variable "unix" should match "^\d{10}/\d{13}$"
    Given set variable "http" to "<<live_today(-1d, http)>>/<<run_today(time)>>"
    Then variable "http" should match "^\w{3}, \d\d \w{3} \d{4} \d\d:\d\d:\d\d GMT/\d\d:\d\d:\d\d$"
