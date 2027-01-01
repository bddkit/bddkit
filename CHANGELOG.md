# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.8.4](https://github.com/bddkit/bddkit/compare/v0.8.3...v0.8.4) - 2027-01-01

### Added

- emit evidence from a plugin's failure context

### Other

- update the plugin index's ABI map
- describe evidence from a failure context, ABI 8
- move the evidence emitters and the failure context into submodules
- update the plugin index's ABI map

## [0.8.3](https://github.com/bddkit/bddkit/compare/v0.8.2...v0.8.3) - 2026-12-24

### Added

- check that an assertion holds for a period

### Fixed

- *(plugin)* leave no plugin instance behind an interrupted run

### Other

- describe held assertions ([#421](https://github.com/bddkit/bddkit/pull/421))
- *(plugin)* move the instance lifecycle out of plugin/mod.rs
- update the plugin index's ABI map

## [0.8.2](https://github.com/bddkit/bddkit/compare/v0.8.1...v0.8.2) - 2026-12-23

### Added

- *(vars)* date functions now, today and their live_ and run_ forms

## [0.8.1](https://github.com/bddkit/bddkit/compare/v0.8.0...v0.8.1) - 2026-12-21

### Added

- *(templates)* @imports(<name>) declares the caller variables a template reads

### Other

- update the plugin index's ABI map

## [0.8.0](https://github.com/bddkit/bddkit/compare/v0.7.1...v0.8.0) - 2026-12-20

### Added

- *(doctor)* check the Examples rows of every template file
- *(telemetry)* count step templates and their calls
- *(steps)* steps list shows templates and macros and takes --env
- *(events)* a failure inside a template names its file and line
- *(templates)* @docstring(<name>) passes a doc string to a template call
- *(requires)* [**breaking**] inherit @requires through templates, includes and macros
- *(templates)* run a template file on its own as a synthetic call
- *(templates)* a registry of Gherkin step templates called by name
- *(validate)* one static call graph over macros and includes
- *(events)* name the definition a macro call or an include ran

### Fixed

- *(steps)* cut a JSON mismatch per line so a long expected keeps the actual line
- *(validate)* name the Examples row of an Outline step that fails validation
- *(templates)* @exports never returns a parameter
- *(steps)* mask then cut path and contains error messages

### Other

- *(steps)* use bddkit-crate-json's ends_in_count instead of a local copy
- *(steps)* templates and macros are listed by steps list
- *(templates)* parameters never come back through @exports
- *(events)* templates and nested step_skipped in the event stream page
- *(skill)* templates as the way to reuse steps
- *(reuse)* split reuse.md into docs/reuse/, templates first
- *(templates)* @docstring on a template
- update the plugin index's ABI map
- *(requires)* inherited requirements, own page for @requires
- *(templates)* standalone run of a template file, the invariant 2 exception and the stream field
- *(templates)* parameters, the two syntaxes by file type and the <x> rule first
- *(templates)* pin typed, secret and Outline-free parameters of a template call
- *(templates)* the templates key, the reuse section and the module map

## [0.7.1](https://github.com/bddkit/bddkit/compare/v0.7.0...v0.7.1) - 2026-12-18

### Added

- *(plugin)* optional utility on a step spec, ABI 7 ([#377](https://github.com/bddkit/bddkit/pull/377))
- *(steps)* mark utility steps and report them in step_started

### Fixed

- *(config)* make ${APP_ENV} in the config the selected environment

### Other

- *(skill)* utility steps and the comment and section rules, current positioning ([#378](https://github.com/bddkit/bddkit/pull/378))
- describe utility steps and the utility field of step_started

## [0.7.0](https://github.com/bddkit/bddkit/compare/v0.6.5...v0.7.0) - 2026-12-15

### Added

- *(plugin)* scenario_end and file_end hooks and the media event (ABI 6)
- *(vars)* [**breaking**] filters in extract and count steps over a variable
- *(telemetry)* send the version and ABI of each official plugin that loaded

### Fixed

- *(deps)* update crates with RustSec advisories or yanked versions
- *(cli)* describe bddkit as acceptance testing for any system, not only an HTTP API
- point the init config header and the old-config error at existing docs

### Other

- check dependencies with cargo deny
- ABI 6 end hooks, the media event and the url diagnostic field
- *(plugin)* move the ABI tests to their own file
- update the plugin index's ABI map
- JSON paths and count steps over a variable
- *(steps)* move the registry tests to their own file
- ignore the .openidea/ IDE folder
- a short README and the reference split into one file per feature

## [0.6.5](https://github.com/bddkit/bddkit/compare/v0.6.4...v0.6.5) - 2026-12-09

### Added

- *(steps)* steps list --json exposes a plugin step's sets_vars

## [0.6.4](https://github.com/bddkit/bddkit/compare/v0.6.3...v0.6.4) - 2026-12-08

### Added

- *(select)* --tag=~name excludes scenarios ([#337](https://github.com/bddkit/bddkit/pull/337))
- *(requires)* list and doctor show what would be skipped ([#336](https://github.com/bddkit/bddkit/pull/336))
- *(requires)* fail_on_skip makes an unmet requirement exit 2 ([#335](https://github.com/bddkit/bddkit/pull/335))
- *(requires)* skip a scenario whose @requires is not met ([#334](https://github.com/bddkit/bddkit/pull/334))

### Other

- *(runner)* move the file result helpers into runner/results.rs
- update the plugin index's ABI map

## [0.6.3](https://github.com/bddkit/bddkit/compare/v0.6.2...v0.6.3) - 2026-12-07

### Added

- *(config)* provide ${BDDKIT_CONFIG_DIR} when expanding the config ([#331](https://github.com/bddkit/bddkit/pull/331))
- *(registry)* list the vault plugin
- *(events)* a Show step and Print table: record what they printed ([#327](https://github.com/bddkit/bddkit/pull/327))

### Fixed

- *(report)* the no-evidence warning names the systems under test ([#327](https://github.com/bddkit/bddkit/pull/327))

### Other

- *(events)* the one exception to the --evidence switch ([#327](https://github.com/bddkit/bddkit/pull/327))

## [0.6.2](https://github.com/bddkit/bddkit/compare/v0.6.1...v0.6.2) - 2026-12-01

### Added

- *(upgrade)* --json report, plugins-only upgrade and rollback --check ([#322](https://github.com/bddkit/bddkit/pull/322))

### Other

- *(upgrade)* document the JSON report, plugins-only upgrade and rollback check ([#322](https://github.com/bddkit/bddkit/pull/322))
- *(skill)* the second round of the UI's MCP tools ([#321](https://github.com/bddkit/bddkit/pull/321))

## [0.6.1](https://github.com/bddkit/bddkit/compare/v0.6.0...v0.6.1) - 2026-11-28

### Added

- doctor warns about an untyped macro parameter written in quotes ([#313](https://github.com/bddkit/bddkit/pull/313))
- the stream carries a step's role, negative assertions and polling attempts ([#314](https://github.com/bddkit/bddkit/pull/314))
- --env-local-from reads the *.local .env layers from another checkout ([#312](https://github.com/bddkit/bddkit/pull/312))
- mark negative assertions on plugin steps and built-ins ([#311](https://github.com/bddkit/bddkit/pull/311))

### Other

- tell the agent skill about --env-local-from
- move the evidence sources of the event stream into events/sources.rs
- *(plugin)* move the library tests into library/tests.rs ([#311](https://github.com/bddkit/bddkit/pull/311))

## [0.6.0](https://github.com/bddkit/bddkit/compare/v0.5.3...v0.6.0) - 2026-11-25

### Added

- *(events)* number the polling attempt that produced evidence ([#303](https://github.com/bddkit/bddkit/pull/303))
- *(events)* report the app env, env layers and fail-fast in run_started ([#302](https://github.com/bddkit/bddkit/pull/302))
- *(registry)* index etcd 0.5.0 for ABI 4 ([#307](https://github.com/bddkit/bddkit/pull/307))
- *(registry)* index etcd 0.4.0 for ABI 4 ([#298](https://github.com/bddkit/bddkit/pull/298))
- *(config)* [**breaking**] resolve paths and macro_paths against the config's folder ([#301](https://github.com/bddkit/bddkit/pull/301))
- *(list)* add list-all, many configs in one process
- *(registry)* point the etcd plugin at 0.3.0 ([#296](https://github.com/bddkit/bddkit/pull/296))
- *(registry)* point the etcd plugin at 0.2.0 ([#294](https://github.com/bddkit/bddkit/pull/294))
- *(registry)* list the etcd plugin ([#291](https://github.com/bddkit/bddkit/pull/291))

### Fixed

- *(config)* add the format-change hint only to an old-shape config ([#289](https://github.com/bddkit/bddkit/pull/289))

### Other

- *(events)* move the Trace tests into events/tests.rs ([#303](https://github.com/bddkit/bddkit/pull/303))
- Merge pull request #305 from bddkit/feat/issue-301-config-paths
- *(config)* state how paths and macro_paths resolve ([#301](https://github.com/bddkit/bddkit/pull/301))
- *(privacy)* move the process-wide sink into privacy/process.rs
- *(skill)* name the run handle and the project argument of the MCP tools ([#262](https://github.com/bddkit/bddkit/pull/262))
- *(skill)* prefer the bddkit MCP tools when available ([#262](https://github.com/bddkit/bddkit/pull/262))

## [0.5.3](https://github.com/bddkit/bddkit/compare/v0.5.2...v0.5.3) - 2026-11-21

### Added

- bddkit ui offers to install the local UI ([#287](https://github.com/bddkit/bddkit/pull/287))

### Fixed

- build the Linux releases against glibc 2.34 ([#285](https://github.com/bddkit/bddkit/pull/285))

### Other

- move the install tests into install/tests.rs
- state the glibc 2.34 floor for the Linux binaries and plugins ([#285](https://github.com/bddkit/bddkit/pull/285))
- point the test references at the split test directories ([#261](https://github.com/bddkit/bddkit/pull/261))
- move the stages of run_suite to suite.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split doctor::check and check_features into doctor/stages.rs and doctor/features.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split upgrade::run_inner, staging steps go to upgrade/stage.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- move Plugins::load_collecting steps to plugin/load.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split report::command::run into check_outputs and write_pages ([#259](https://github.com/bddkit/bddkit/pull/259))
- split the init questionnaire and plugin install step ([#259](https://github.com/bddkit/bddkit/pull/259))
- split plugin update entry and prune scan out of plugin/manage.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split the encode worker out of report::embed::encode ([#259](https://github.com/bddkit/bddkit/pull/259))
- move macro catalog validation to steps/macro_check.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split LoadedFeature::resolve line selection ([#259](https://github.com/bddkit/bddkit/pull/259))
- flatten VarStack::pop_frame glob export ([#259](https://github.com/bddkit/bddkit/pull/259))
- split Source::scan in annotate.rs ([#259](https://github.com/bddkit/bddkit/pull/259))
- split the long and deeply nested functions in runner.rs ([#259](https://github.com/bddkit/bddkit/pull/259))

## [0.5.2](https://github.com/bddkit/bddkit/compare/v0.5.1...v0.5.2) - 2026-11-15

### Added

- list shows a feature file that does not parse instead of failing ([#263](https://github.com/bddkit/bddkit/pull/263))

### Fixed

- feature parse errors say where and the same thing, a BOM parses, a typo'd keyword is an error ([#267](https://github.com/bddkit/bddkit/pull/267))

### Other

- move select_features into its own module ([#263](https://github.com/bddkit/bddkit/pull/263))

## [0.5.1](https://github.com/bddkit/bddkit/compare/v0.5.0...v0.5.1) - 2026-11-13

### Added

- bddkit <name> runs bddkit-<name> ([#171](https://github.com/bddkit/bddkit/pull/171))
- bddkit list shows what a run would run ([#170](https://github.com/bddkit/bddkit/pull/170))
- select scenarios by file:line and report id

### Fixed

- *(telemetry)* name what the question counts since the split
- *(init)* write no empty api key for a suite without an API

### Other

- code-health limits for agents and plugin authors ([#200](https://github.com/bddkit/bddkit/pull/200))
- file size budget with a ratcheting baseline ([#200](https://github.com/bddkit/bddkit/pull/200))
- clippy policy and the cleanup it needs ([#200](https://github.com/bddkit/bddkit/pull/200))
- *(events)* share scenario and file fields with list
- drop what the docs still say about the built-in API and databases

## [0.5.0](https://github.com/bddkit/bddkit/compare/v0.4.1...v0.5.0) - 2026-11-11

### Added

- list api and db in the plugin index
- [**breaking**] remove the built-in HTTP API and SRP (bddkit/bddkit#240)
- [**breaking**] remove the built-in database kind (bddkit/bddkit#234)
- dev-unreserve, a build without the built-in API and databases
- bddkit_failure_context adds a plugin's context to the failure dump
- class, attempt, options_instance, output, global_vars and source_dir in a plugin's dispatch
- group-scoped plugin handles, eager_init and deprecated switch words
- a plugin's reply carries structured diagnostics and `scan`
- secrets and detail in a plugin's config replies
- plugin step specs take an expression and declare their effects
- plugin ABI 4, and the host loads ABI 3 to 4

### Fixed

- *(init)* ask the plugin index only for a group no installed plugin serves (bddkit/bddkit#227)
- *(resource)* refuse a plugin-group name that expands to something else
- report the resources stage for a plugin instance the plugin refuses ([#225](https://github.com/bddkit/bddkit/pull/225))

### Other

- README for the release without built-in HTTP and databases ([#247](https://github.com/bddkit/bddkit/pull/247))
- list api and db 0.1.0 in the plugin index
- set the version back to 0.4.1, the last release from main
- check a plugin index entry that has only pre-releases
- bddkit 0.5.0-rc.3
- point the HTTP and SRP docs at bddkit-api (bddkit/bddkit#240)
- Merge main into split (bddkit/bddkit#240)
- point the database docs and examples at bddkit-db (bddkit/bddkit#234)
- update the plugin index's ABI map
- check each plugin's groups against its latest release in the index job (bddkit/bddkit#229)
- bddkit 0.5.0-rc.2
- point plugin authors at bddkit-db and bddkit-api for ABI 4 in use
- bddkit 0.5.0-rc.1
- state every ABI 4 default, correct the fixture claims, align the ABI_MIN comment
- document plugin ABI 4 as one whole, the compatibility rule and the move to ABI 4

## [0.4.1](https://github.com/bddkit/bddkit/compare/v0.4.0...v0.4.1) - 2026-11-04

### Added

- upgrade keeps plugins the staged binary still accepts
- resolve the version of plugin install owner/repo through the plugin index
- one doctor row per plugin instance, and every refused instance reported
- --default <group>=<name> and BDDKIT_DEFAULT_<GROUP> for every resource group
- install the plugins a suite needs from its config
- accept an empty resources.<group> that no plugin serves
- *(plugins)* list the script plugin in the index (bddkit/bddkit#55)

### Other

- Merge pull request #201 from bddkit/feat/issue-191-doctor-plugin-rows
- let the validation loop reject an instance in an unserved group
- say an empty unserved group is accepted; fix a displaced test doc comment
- render HTTP and SQL diagnostics from structured data
- run the core's tests without the built-in HTTP API and databases
- add a barrier step to the worker fixture and a one-evidence step to the echo fixture
- move the debug-mode steps and the variable check helpers out of the API and DB step files
- move the JSON matcher into the bddkit-crate-json crate
- update the plugin index's ABI map
- Merge pull request #175 from sergeym/docs/upgrade-force-abi
- split CLAUDE.md into cascading per-subsystem files
- say what upgrade --force leaves behind across an ABI bump (bddkit/bddkit#173)

## [0.4.0](https://github.com/bddkit/bddkit/compare/v0.3.4...v0.4.0) - 2026-10-30

### Added

- *(plugin)* bddkit_validate_step checks a plugin step before the first request (bddkit/bddkit#55)
- *(plugin)* raw_docstring steps are not interpolated (bddkit/bddkit#55)
- *(plugin)* the file's variables in the dispatch request (bddkit/bddkit#55)
- *(plugin)* wants_vars and raw_docstring step flags (bddkit/bddkit#55)
- *(vars)* visible variables and the secret test a plugin needs (bddkit/bddkit#55)
- *(plugin)* plugin ABI generation 3 (bddkit/bddkit#55)
- *(config)* flag, environment variable and config key for the run's options (bddkit/bddkit#102)
- *(doctor)* one finding per problem, explain and suggest for an unknown step (bddkit/bddkit#91)
- *(steps)* [**breaking**] quotes around typed step parameters are optional, decided by the type (bddkit/bddkit#79)
- *(doctor)* hint on include results read from the shared response and on exports never set (bddkit/bddkit#149)

### Fixed

- *(plugin)* a failed same-version reinstall keeps the working copy (bddkit/bddkit#69)
- *(plugin)* keep a release another lock file still points at (bddkit/bddkit#69)
- *(plugin)* write a symlinked lock file through the link (bddkit/bddkit#69)
- *(plugin)* write lock files atomically (bddkit/bddkit#69)
- *(plugin)* refuse before the network, warn on shadow correctly, time out (bddkit/bddkit#69)

### Other

- update the plugin index's ABI map
- *(plugin)* ABI 3 — vars, raw_docstring and validate_step (bddkit/bddkit#55)
- *(plugin)* update with a failing entry, dry-run, absolute user path, hand-written remove, lock shape (bddkit/bddkit#69)
- *(plugin)* one dll_name helper per side of the binary/integration boundary (bddkit/bddkit#69)
- Merge pull request #164 from sergeym/fix/issue-69-plugin-atomicity
- *(doctor)* share the include helpers, give up on plugin steps and Outline names in the include hints (bddkit/bddkit#149)

## [0.3.4](https://github.com/bddkit/bddkit/compare/v0.3.3...v0.3.4) - 2026-10-27

### Added

- *(telemetry)* failures by class on run payloads, schema 2 (bddkit/bddkit#119)
- *(telemetry)* send the payload, once per command, within 1.5 s (bddkit/bddkit#118)
- *(telemetry)* decide, ask and record anonymous usage counts (bddkit/bddkit#116)
- *(init)* bddkit init sets up a suite from questions or flags (bddkit/bddkit#115)
- *(api)* response header contains/does not contain/matches/does not match steps (bddkit/bddkit#146)

### Fixed

- *(feature)* rows inherit the tags of their Examples block (bddkit/bddkit#139)
- *(doctor)* privacy hint skips secret macro parameters and says where it found a name (bddkit/bddkit#148)

### Other

- *(telemetry)* README section, docs/telemetry.md, CLAUDE.md gotchas (bddkit/bddkit#116)
- *(init)* README quick start, plugin index pitch, CLAUDE.md gotcha and module map (bddkit/bddkit#115)
- Merge pull request #155 from sergeym/fix/issue-148-doctor-secret-param
- README example no longer calls unique(email) an address (bddkit/bddkit#150)

## [0.3.3](https://github.com/bddkit/bddkit/compare/v0.3.2...v0.3.3) - 2026-10-25

### Added

- *(doctor)* an evidence row for the variables run would refuse (bddkit/bddkit#125)
- *(events)* evidence sources — marked steps and failed scenarios (bddkit/bddkit#125)
- *(report)* failure classes in the event stream and every report (bddkit/bddkit#113)
- *(report)* Markdown report for agents (bddkit/bddkit#112)
- *(report)* an interrupt leaves no temporary file; docs and CI for --embed-artifacts (bddkit/bddkit#111)
- *(report)* a progress line on a terminal (bddkit/bddkit#111)
- *(report)* --embed-images lossy and --embed-quality (bddkit/bddkit#111)
- *(report)* --embed-images lossless, PNG as lossless WebP (bddkit/bddkit#111)
- *(report)* embed the files a report links to, as they are (bddkit/bddkit#111)
- *(report)* --embed-* flags and their refusals (bddkit/bddkit#111)

### Fixed

- *(cli)* --evidence takes its sources after an = (bddkit/bddkit#125)
- *(events)* review fixes for evidence sources (bddkit/bddkit#125)

### Other

- ship the bddkit Agent Skill (bddkit/bddkit#147)
- point repository and plugin links at the bddkit account

## [0.3.2](https://github.com/bddkit/bddkit/compare/v0.3.1...v0.3.2) - 2026-10-18

### Added

- bddkit report renders an event stream as one self-contained HTML page (bddkit/bddkit#110)
- step comments, disabled steps and sections in the event stream (bddkit/bddkit#109)
- the Cucumber JSON report carries descriptions, tags and the feature's line (bddkit/bddkit#108)
- descriptions, tags, rule and selection in the event stream (bddkit/bddkit#108)
- bddkit plugin prune removes plugin versions no lock references (bddkit/bddkit#124)
- bddkit upgrade moves the binary and its plugins together, with rollback (bddkit/bddkit#123)
- daily job that keeps the plugin index's ABI map current (bddkit/bddkit#122)

### Fixed

- run, validate and include scenarios written inside Rule: blocks (bddkit/bddkit#107)

### Other

- the report command, and a self-test report on every CI run (bddkit/bddkit#110)
- move report.rs to report/mod.rs (bddkit/bddkit#110)
- update the plugin index's ABI map
- the new event stream and report fields (bddkit/bddkit#108)
- read descriptions and tag lines from the source text (bddkit/bddkit#108)

## [0.3.1](https://github.com/bddkit/bddkit/compare/v0.3.0...v0.3.1) - 2026-10-16

### Fixed

- install and update only plugin releases built for the host's ABI (bddkit/bddkit#121)

## [0.3.0](https://github.com/bddkit/bddkit/compare/v0.2.2...v0.3.0) - 2026-10-13

### Added

- [**breaking**] plugin evidence hint, declared secrets and secret step groups (bddkit/bddkit#90)
- add run --evidence, resolved values, exchanges, statements and diagnostics in the stream (bddkit/bddkit#89)
- mask secrets in everything bddkit prints or writes (bddkit/bddkit#87)
- add run --artifacts-dir, one relocatable root for evidence files (bddkit/bddkit#88)
- add run --events, a line-delimited stream of run lifecycle events (bddkit/bddkit#86)
- add I attach the file step for multipart/form-data uploads (bddkit/bddkit#93)
- [**breaking**] exit 143 on SIGTERM and 129 on SIGHUP (bddkit/bddkit#85)
- add Print table: debug step with aligned columns (bddkit/bddkit#92)
- accept a <<variable>> in a typed step position ([#66](https://github.com/bddkit/bddkit/pull/66))
- [**breaking**] macro templates are Cucumber Expressions ([#66](https://github.com/bddkit/bddkit/pull/66))
- declare builtin steps as Cucumber Expressions ([#66](https://github.com/bddkit/bddkit/pull/66))
- clean up after an interrupted run (issue #62)
- add curl/irm install scripts for GitHub Releases
- warn when a global variable write has no visible effect (issue #51)

### Fixed

- hand install.sh off to install.ps1 on Windows and download with curl.exe (bddkit/bddkit#81)
- keep file parts in the multipart dump and check attached files in macro bodies (bddkit/bddkit#93)
- resolve nested I include paths relative to the including file (issue #76)
- abort the interrupt listener once a run finishes normally

### Other

- describe --evidence (bddkit/bddkit#89)
- add selftest/, bddkit run by bddkit through the exec plugin (bddkit/bddkit#87)
- specify and describe privacy masking (bddkit/bddkit#87)
- demonstrate file upload in examples with a variable path, extraction and several files (bddkit/bddkit#93)
- add appium to the plugin registry
- demonstrate typed parameters and typed-position variables in examples ([#66](https://github.com/bddkit/bddkit/pull/66))
- compile the builtin step table once ([#66](https://github.com/bddkit/bddkit/pull/66))
- step declarations as Cucumber Expressions, typed variables ([#66](https://github.com/bddkit/bddkit/pull/66))
- define a <<…>> slot once, as a group-free PLACEHOLDER

## [0.2.2](https://github.com/bddkit/bddkit/compare/v0.2.1...v0.2.2) - 2026-09-28

### Added

- bddkit plugin list, install, update, remove and show (issue #49)
- add call-site export prefix to I include (issue #52)
- log a macro's exported variables in debug mode (issue #53)
- run an included scenario inline, sharing World state, exporting declared variables
- detect an include cycle and cap include nesting at 16, recursively
- validate an include's target, scenario and with: table before the first request
- validate an include's with: table and build its concrete scenario
- resolve an include's target file and pick its scenario
- register the I include step patterns
- collect the Outline placeholders a scenario's steps use
- parse the @exports scenario tag
- show each database query's duration in debug mode (issue #54)
- default config file lookup (issue #48)
- assertions over a variable's text, and extract from a variable ([#39](https://github.com/bddkit/bddkit/pull/39))

### Fixed

- address final review findings for I include (with: syntax, docstring gap, error chains, docs accuracy)
- normalize feature-file paths to forward slashes in output (issue #56)

### Other

- document bddkit plugin commands, data directories and the release convention
- remove tempfile dependency, dedupe with: shape-checking, extract acceptance test helper
- document I include and its known limitations
- thread the current file's path through execute_step's recursion
- revert manual CHANGELOG edit — release-plz generates it
- check formatting (cargo fmt --check)
- cargo fmt (root + fixture plugins)
- Merge pull request #59 from sergeym/feat/issue-39-variable-assertions

## [0.2.1](https://github.com/bddkit/bddkit/compare/v0.2.0...v0.2.1) - 2026-09-20

### Added

- run --junit / --cucumber-json write machine-readable reports
- bddkit doctor honors --bddkit-dir and reports the lock chain
- --bddkit-dir / BDDKIT_DIR override for the lock chain
- read plugins.yaml through the layered directory chain
- base/local candidate files per bddkit layer
- layered .bddkit directory resolver
- *(doctor)* report a step whose resource group declares nothing (issue #42)
- implicit_instance in the plugin manifest (issue #37)
- assertions on a raw (non-JSON) response body (issue #4)
- JSON absence assertions (issue #22)

### Other

- the .bddkit layer chain, --bddkit-dir, plugins.local.yaml, and doctor's chain report

## [0.2.0](https://github.com/sergeym/bddkit/compare/v0.1.1...v0.2.0) - 2026-09-06

### Added

- `bddkit version`, and a `--version` that points somewhere
- `<<run_id>>` and condition operators, for run-scoped cleanup
- a plugin manifest declares the form of a field's value
- `bddkit resource add`, a validated resource written into the config
- `bddkit resource fields`, and the host side of the plugin config contract
- *(plugin)* describe a group's config fields and probe it live
- `bddkit doctor`, a suite check that does not need a run
- *(db)* fill insert result variables without RETURNING
- *(db)* pick the platform from the connection
- *(db)* the MySQL and MariaDB dialect
- *(plugin)* list plugin steps and their descriptions
- *(cli)* bddkit steps list
- *(steps)* step templates and translated descriptions
- *(steps)* group, description and named parameters for every step
- *(cli)* [**breaking**] run is now a subcommand

### Fixed

- *(steps)* usable help line, honest json filtering and plugin templates

### Other

- MySQL and MariaDB support
- *(db)* run every connection through sqlx::Any
- *(db)* move the SQL dialect behind a Platform trait
- leave the version and changelog to release-plz
- the steps command and the run split

## [0.1.1](https://github.com/sergeym/bddkit/compare/v0.1.0...v0.1.1) - 2026-08-27

### Added

- give each feature file a working directory
- *(plugin)* per_worker instances, one per feature file
- *(plugin)* load at startup, drop after the pool drains
- *(runner)* dispatch plugin steps off the executor
- *(plugin)* plugin steps, selected per scenario
- *(plugin)* eager config validation, lazy instances
- *(config)* opaque resource groups served by plugins
- *(plugin)* load a cdylib over a JSON ABI

### Other

- the plugin contract, and a plugin written against it
- *(plugin)* end-to-end acceptance for the plugin layer
- run the examples against a local Smocker mock server
