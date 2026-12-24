mod arming;
pub(crate) mod call_graph;
mod templates;
pub(crate) use templates::{check_rows, check_template_body};

use crate::feature::{LoadedFeature, TagFilter, display_path};
use crate::steps::{Registry, StepTarget};
use call_graph::{Chain, Node};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Problem {
    pub file: PathBuf,
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "  {}:{}\n    {}",
            display_path(&self.file),
            self.line,
            self.message.replace('\n', "\n    ")
        )
    }
}

struct SelectedStep {
    text: String,
    line: usize,
    /// The `|` line of the `Examples` row this step was expanded for.
    row_line: Option<usize>,
    docstring: Option<String>,
    table: Option<Vec<Vec<String>>>,
}

/// Matches every step of every file before the first request. Returns ALL
/// problems at once — a run that fails midway due to a typo costs more
/// than a full check that takes milliseconds. One exception: a file with
/// another problem is not checked for `hold` armed with `within` (`arming`),
/// which follows calls and needs every one to resolve.
pub fn check(features: &[&LoadedFeature], reg: &Registry, filter: &TagFilter) -> Vec<Problem> {
    check_reaching(features, reg, filter).0
}

/// `check`, and the templates the selected steps reach, directly or through
/// macros, includes and other templates: `doctor` tells a template nobody
/// calls from one that is called and broken.
pub fn check_reaching(
    features: &[&LoadedFeature],
    reg: &Registry,
    filter: &TagFilter,
) -> (Vec<Problem>, std::collections::BTreeSet<usize>) {
    let mut problems = Vec::new();
    let mut reached = std::collections::BTreeSet::new();
    let mut validated = std::collections::BTreeSet::new();
    for lf in features {
        let base_dir = lf
            .path
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        if lf.is_template() {
            problems.extend(templates::check_rows(reg, lf, filter));
        }
        for step in selected_steps(lf, filter) {
            let at = format!("{}:{}", display_path(&lf.path), step.line);
            let mut chain = Chain::default();
            let verdict = check_step(reg, &step, &base_dir, &mut chain, at.clone());
            validated.extend(chain.templates());
            reached.extend(chain.templates());
            if let Err(message) = verdict {
                // The check stops at the first bad step, so what a call reaches
                // after it is found by a walk that only follows calls.
                let mut walk = Chain::default();
                let step_at = at.clone();
                reach_step(reg, &step, &base_dir, &mut walk, at);
                reached.extend(walk.templates());
                // A cell value caused it as often as the step text: name the row.
                let (line, message) = match step.row_line {
                    Some(row) => (row, format!("{message}\n(row of the step at {step_at})")),
                    None => (step.line, message),
                };
                problems.push(Problem {
                    file: lf.path.clone(),
                    line,
                    message,
                });
            }
        }
    }
    templates::settle(reg, &mut reached, &mut validated, &mut problems);
    let clean: Vec<&LoadedFeature> = features
        .iter()
        .copied()
        .filter(|lf| !problems.iter().any(|p| p.file == lf.path))
        .collect();
    problems.extend(arming::check(&clean, reg, filter));
    (problems, reached)
}

/// The templates a step reaches, without checking anything else about it.
// ponytail: an error in an include inside a template body still ends this
// walk early; follow includes with a graph-only walk if that ever shows.
fn reach_step(reg: &Registry, step: &SelectedStep, base_dir: &Path, chain: &mut Chain, at: String) {
    let _ = match reg.find(&step.text) {
        Ok(Some((StepTarget::Template(index), _))) => reg.walk_template(index, chain, at),
        Ok(Some((StepTarget::Macro(index), _))) => reg.walk_macro(index, chain, at),
        Ok(Some((StepTarget::Builtin { id, .. }, caps))) if call_graph::is_include(id) => {
            let scenario = (id == crate::steps::StepId::IncludeScenario).then(|| caps[1].as_str());
            check_include_call(&caps[0], scenario, base_dir, None, reg, chain, at)
        }
        _ => Ok(()),
    };
}

/// One step of a feature file: matched, and checked for what it calls.
fn check_step(
    reg: &Registry,
    step: &SelectedStep,
    base_dir: &Path,
    chain: &mut Chain,
    at: String,
) -> Result<(), String> {
    match reg.find(&step.text) {
        Ok(Some((StepTarget::Builtin { id, .. }, caps))) if call_graph::is_include(id) => {
            if step.docstring.is_some() {
                return Err("I include does not support a docstring".into());
            }
            let scenario_name =
                (id == crate::steps::StepId::IncludeScenario).then(|| caps[1].as_str());
            check_include_call(
                &caps[0],
                scenario_name,
                base_dir,
                step.table.as_deref(),
                reg,
                chain,
                at,
            )
        }
        Ok(Some((target, caps))) => check_target(
            reg,
            &target,
            &caps,
            Attached {
                docstring: step.docstring.as_deref(),
                table: step.table.as_deref(),
            },
            base_dir,
            chain,
            at,
        ),
        Ok(None) => Err(format!(
            "unknown step: {:?}{}",
            step.text,
            reg.unknown_step_detail(&step.text)
        )),
        Err(e) => Err(e),
    }
}

/// Every step a run would execute from this file. Background is always
/// included: it runs before every selected scenario. Filtered-out scenarios
/// are not — a typo in something that never runs must not fail the run.
fn selected_steps(lf: &LoadedFeature, filter: &TagFilter) -> Vec<SelectedStep> {
    let mut all_steps: Vec<SelectedStep> = Vec::new();
    let mut push = |text: String, line, row_line, docstring, table| {
        all_steps.push(SelectedStep {
            text,
            line,
            row_line,
            docstring,
            table,
        });
    };
    let from_background = |bg: &gherkin::Background| {
        bg.steps
            .iter()
            .map(|s| {
                (
                    s.value.clone(),
                    s.position.line,
                    s.docstring.clone(),
                    s.table.as_ref().map(|t| t.rows.clone()),
                )
            })
            .collect::<Vec<_>>()
    };
    for (text, line, doc, table) in lf.feature.background.iter().flat_map(from_background) {
        push(text, line, None, doc, table);
    }
    // A rule's Background, like a filtered-out scenario, only counts when
    // something under that rule will run.
    for rule in &lf.feature.rules {
        if !rule.scenarios.iter().any(|sc| lf.keeps_a_row(filter, sc)) {
            continue;
        }
        for (text, line, doc, table) in rule.background.iter().flat_map(from_background) {
            push(text, line, None, doc, table);
        }
    }
    for sc in lf.scenarios().map(|r| r.scenario) {
        for ex in lf.expand(sc) {
            if !lf.selects_row(filter, sc, &ex) {
                continue;
            }
            for st in ex.steps {
                // Only a step the row's cells changed can be wrong because of
                // them; a typo written in the step stays on the step's line.
                let written = sc.steps.iter().find(|s| s.position.line == st.line);
                let changed = written.is_some_and(|w| {
                    w.value != st.text
                        || w.docstring != st.docstring
                        || w.table.as_ref().map(|t| &t.rows) != st.table.as_ref()
                });
                let row_line = ex.row_line.filter(|_| changed);
                push(st.text, st.line, row_line, st.docstring, st.table);
            }
        }
    }
    all_steps
}

/// The steps `check` matched, asked a second question: does the resource each
/// one reaches for exist. `unserved` answers `Some(message)` for a step whose
/// group has nothing declared to run on. One finding per file and message —
/// the first such step names the line, every later one would only repeat it.
///
/// Deliberately NOT part of `check`, and so never a reason for `run` to exit
/// 2: a suite may declare an empty group and keep the scenarios using it out
/// with `--tag`, and `run` does not know what will be selected until it is.
/// `doctor` applies no filter, so it is the one caller with an answer.
pub fn unserved_resources(
    features: &[&LoadedFeature],
    reg: &Registry,
    filter: &TagFilter,
    unserved: impl Fn(&StepTarget) -> Option<String>,
) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    for lf in features {
        for step in selected_steps(lf, filter) {
            let Ok(Some((target, _))) = reg.find(&step.text) else {
                continue;
            };
            let Some(message) = unserved(&target) else {
                continue;
            };
            if problems
                .iter()
                .any(|p| p.file == lf.path && p.message == message)
            {
                continue;
            }
            problems.push(Problem {
                file: lf.path.clone(),
                line: step.line,
                message,
            });
        }
    }
    problems
}

/// One include call, checked in full: literal path, resolution, scenario
/// selection, its `with:`/Examples shape, and — recursively — every step of
/// the selected scenario itself (Background + body), including any further
/// `I include` or macro call it contains. `chain` holds the calls open above
/// this one and `at` is the `file:line` that wrote it: a cycle or a nesting
/// over `MAX_DEPTH` is refused with the whole chain, for any mix of macros and
/// includes (`call_graph`).
pub(crate) fn check_include_call(
    path_literal: &str,
    scenario_name: Option<&str>,
    base_dir: &Path,
    with_table: Option<&[Vec<String>]>,
    reg: &Registry,
    chain: &mut Chain,
    at: String,
) -> Result<(), String> {
    crate::include::check_literal(path_literal)?;
    // The `with:` row is interpolated in the caller's scope.
    let row = with_table.into_iter().flatten().skip(1).flatten();
    crate::vars::check_dates(row.map(String::as_str))?;
    let resolved = crate::include::resolve(path_literal, base_dir)?;
    if let Some(calls) = reg.templates().calls_in(&resolved) {
        return Err(format!(
            "I include {path_literal:?}: {} is a template file; call it as: {calls}",
            display_path(&resolved)
        ));
    }
    let canonical = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());
    let included = crate::feature::load(&resolved).map_err(|e| e.to_string())?;
    let crate::feature::ScenarioRef { scenario, rule } =
        crate::include::select_scenario(&included, scenario_name)?;
    crate::feature::exports_of(&included, scenario)?;
    crate::runner::requires::check_tags(&included)?;
    let label = match scenario_name {
        Some(name) => format!("I include {path_literal:?} scenario {name:?}"),
        None => format!("I include {path_literal:?}"),
    };
    chain.enter(Node::Include(canonical, scenario.name.clone()), label, at)?;
    let expanded = crate::include::build_scenario(scenario, with_table)?;
    let included_base = resolved
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let background = included.background_steps(rule);

    for step in background.iter().chain(expanded.steps.iter()) {
        let here = format!("{}:{}", display_path(&resolved), step.line);
        check_include_body_step(step, &included_base, reg, chain, here.clone()).map_err(|e| {
            if chain.refused() {
                e
            } else {
                format!("{here}: {e}")
            }
        })?;
    }
    chain.leave();
    Ok(())
}

/// The absolute directory a plugin step's file sits in, from the directory the
/// run knows it by. A file given as `a.feature` has the parent `""`, which
/// stands for the working directory, and an included `../inc/x.feature` leaves
/// a `..` in it, which is collapsed by name. No symlink is resolved:
/// `canonicalize` would, and adds `\\?\` on Windows.
// ponytail: `..` is dropped lexically, so a directory reached through a
// symlink may differ from the real parent; `canonicalize` if that ever bites.
pub(crate) fn source_dir(dir: &Path) -> String {
    use std::path::Component;
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let absolute = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut clean = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    clean.display().to_string()
}

/// A plugin step is checked by its plugin, on the RAW step: no variable has a
/// value yet, so captures, doc string and table are as written. One function
/// for the three places a step can sit (a feature file, an include body, a
/// macro body); any other target passes.
pub(crate) fn check_plugin_step(
    reg: &Registry,
    target: &StepTarget,
    caps: &[String],
    docstring: Option<&str>,
    table: Option<&[Vec<String>]>,
    base_dir: &Path,
) -> Result<(), String> {
    let (&StepTarget::Plugin { lib, step, .. }, Some(plugins)) = (target, reg.plugins()) else {
        return Ok(());
    };
    let request = serde_json::json!({
        "args": caps, "docstring": docstring, "table": table,
        "source_dir": source_dir(base_dir),
    });
    plugins
        .validate_step(lib, step, &request.to_string())
        .unwrap_or(Ok(()))
}

fn check_include_body_step(
    step: &crate::feature::ExpandedStep,
    base_dir: &Path,
    reg: &Registry,
    chain: &mut Chain,
    at: String,
) -> Result<(), String> {
    match reg.find(&step.text) {
        Ok(Some((StepTarget::Builtin { id, .. }, caps))) if call_graph::is_include(id) => {
            if step.docstring.is_some() {
                return Err("I include does not support a docstring".into());
            }
            let scenario_name =
                (id == crate::steps::StepId::IncludeScenario).then(|| caps[1].as_str());
            check_include_call(
                &caps[0],
                scenario_name,
                base_dir,
                step.table.as_deref(),
                reg,
                chain,
                at,
            )
        }
        Ok(Some((target, caps))) => check_target(
            reg,
            &target,
            &caps,
            Attached {
                docstring: step.docstring.as_deref(),
                table: step.table.as_deref(),
            },
            base_dir,
            chain,
            at,
        ),
        Ok(None) => Err(format!(
            "unknown step: {:?}{}",
            step.text,
            reg.unknown_step_detail(&step.text)
        )),
        Err(e) => Err(e),
    }
}

/// What a step carries besides its text.
#[derive(Clone, Copy)]
struct Attached<'a> {
    docstring: Option<&'a str>,
    table: Option<&'a [Vec<String>]>,
}

/// A matched step that is not an include: a macro or a template call is
/// checked by `Registry::refuse_attached`, and followed; a plugin step is its
/// plugin's own to check, and a built-in has nothing more to check.
fn check_target(
    reg: &Registry,
    target: &StepTarget,
    caps: &[String],
    attached: Attached<'_>,
    base_dir: &Path,
    chain: &mut Chain,
    at: String,
) -> Result<(), String> {
    reg.refuse_attached(
        target,
        attached.docstring.is_some(),
        attached.table.is_some(),
    )?;
    reg.check_date_args(target, caps, attached.docstring, attached.table)?;
    match *target {
        StepTarget::Macro(index) => {
            reg.walk_macro(index, chain, at.clone())?;
            for template in reg.templates_called_by(index) {
                templates::check_template_call(template, reg, chain, at.clone())?;
            }
            Ok(())
        }
        StepTarget::Template(index) => templates::check_template_call(index, reg, chain, at),
        StepTarget::Builtin { .. } | StepTarget::Plugin { .. } => check_plugin_step(
            reg,
            target,
            caps,
            attached.docstring,
            attached.table,
            base_dir,
        ),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn source_dir_is_absolute_and_collapses_dots_without_touching_the_disk() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(source_dir(Path::new("")), cwd.display().to_string());
        assert_eq!(
            source_dir(Path::new("a/../b")),
            cwd.join("b").display().to_string()
        );
        assert_eq!(
            source_dir(Path::new("/x/y/../z")),
            Path::new("/x/z").display().to_string()
        );
    }

    use super::*;
    use crate::feature::LoadedFeature;
    use crate::macros::MacroCatalog;

    fn loaded(src: &str) -> LoadedFeature {
        LoadedFeature::from_text(PathBuf::from("t.feature"), src).expect("gherkin parses")
    }

    fn macro_registry(name: &str) -> Registry {
        let path = std::env::temp_dir().join(format!(
            "bddkit-validate-macro-{}-{name}.yaml",
            std::process::id()
        ));
        std::fs::write(&path, "- step: I do business\n  do: [Show all variables]\n").unwrap();
        Registry::with_macros(MacroCatalog::load(&[path]).unwrap()).unwrap()
    }

    #[test]
    fn accepts_a_file_of_known_steps() {
        let lf = loaded(
            "\
Feature: f
  Background:
    Given set variable \"a\" to \"b\"
  Scenario: s
    When I am in debug mode
    Then Show all variables
",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn reports_unknown_step_with_file_and_line() {
        let lf = loaded("Feature: f\n  Scenario: s\n    When I refund the order\n");
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].line, 3);
        assert!(
            p[0].message.contains("I refund the order"),
            "{}",
            p[0].message
        );
    }

    #[test]
    fn reports_every_problem_not_just_the_first() {
        let lf = loaded(
            "\
Feature: f
  Scenario: s
    When I refund the order
    Then I ship the order
",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(p.len(), 2, "all problems must be reported at once");
    }

    #[test]
    fn checks_background_steps_too() {
        let lf = loaded(
            "Feature: f\n  Background:\n    Given I refund the order\n  Scenario: s\n    Then Show all variables\n",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].line, 3);
    }

    #[test]
    fn a_filtered_out_scenario_with_a_bad_step_does_not_fail_validation() {
        let lf = loaded(
            "\
Feature: f
  @smoke
  Scenario: selected
    Then Show all variables
  @slow
  Scenario: filtered_out
    When I refund the order
",
        );

        let p = check(
            &[&lf],
            &Registry::new().unwrap(),
            &TagFilter::new(&["smoke".to_string()]),
        );

        assert!(
            p.is_empty(),
            "a typo in an unselected scenario must not fail the run: {p:?}"
        );
    }

    #[test]
    fn checks_expanded_outline_steps() {
        let lf = loaded(
            "\
Feature: f
  Scenario Outline: s
    When I request \"/ping\" using HTTP <method>
    Examples:
      | method |
      | POSTT  |
",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(
            p.len(),
            1,
            "a typo in the method must surface before the run"
        );
    }

    #[test]
    fn a_bad_outline_cell_names_its_examples_row() {
        let lf = loaded(
            "\
Feature: f
  Scenario Outline: s
    When I sleep <n> seconds
    Examples:
      | n   |
      | 1   |
      | abc |
",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].line, 7);
        assert!(
            p[0].message.ends_with("(row of the step at t.feature:3)"),
            "{}",
            p[0].message
        );
    }

    #[test]
    fn a_typo_the_cells_did_not_cause_stays_on_the_step_line() {
        let lf = loaded(
            "\
Feature: f
  Scenario Outline: s
    When I frobnicate
    Examples:
      | n |
      | 1 |
",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].line, 3);
        assert!(
            !p[0].message.contains("row of the step"),
            "{}",
            p[0].message
        );
    }

    #[test]
    fn steps_with_variables_validate_without_values() {
        // Substitution happens in arguments, so matching does not require values.
        let lf = loaded(
            "Feature: f\n  Scenario: s\n    When set variable \"path\" to \"/users/<<userId>>\"\n",
        );
        let p = check(&[&lf], &Registry::new().unwrap(), &TagFilter::new(&[]));
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn an_unserved_group_is_reported_once_per_file_at_its_first_step() {
        let lf = loaded(
            "\
Feature: f
  Scenario: s
    When I am in debug mode
    Then Show all variables
  Scenario: t
    Then Show all variables
",
        );
        let unserved = |target: &StepTarget| match target {
            StepTarget::Builtin { .. } => Some("api declares none".to_string()),
            _ => None,
        };

        let p = unserved_resources(
            &[&lf],
            &Registry::new().unwrap(),
            &TagFilter::new(&[]),
            unserved,
        );

        assert_eq!(p.len(), 1, "one finding per file and group: {p:?}");
        assert_eq!(p[0].line, 3);
        assert_eq!(p[0].message, "api declares none");
    }

    #[test]
    fn a_served_step_is_not_a_finding() {
        let lf = loaded(
            "Feature: f\n  Scenario: s\n    When I frobnicate\n    Then Show all variables\n",
        );

        let p = unserved_resources(
            &[&lf],
            &Registry::new().unwrap(),
            &TagFilter::new(&[]),
            |_| None,
        );

        assert!(
            p.is_empty(),
            "an unknown step is `check`'s finding, not this one: {p:?}"
        );
    }

    #[test]
    fn macro_call_with_docstring_is_rejected_before_running() {
        let lf = loaded(
            "Feature: f\n  Scenario: s\n    When I do business\n      \"\"\"\n      x\n      \"\"\"\n",
        );

        let problems = check(&[&lf], &macro_registry("docstring"), &TagFilter::new(&[]));

        assert_eq!(problems.len(), 1);
        assert!(problems[0].message.contains("docstring"), "{problems:?}");
    }

    #[test]
    fn macro_call_with_table_is_rejected_before_running() {
        let lf = loaded(
            "Feature: f\n  Scenario: s\n    When I do business\n      | value |\n      | x     |\n",
        );

        let problems = check(&[&lf], &macro_registry("table"), &TagFilter::new(&[]));

        assert_eq!(problems.len(), 1);
        assert!(problems[0].message.contains("table"), "{problems:?}");
    }

    #[test]
    fn include_of_a_missing_file_is_a_problem() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-missing-file-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"nope.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(problems.iter().any(|p| p.message.contains("nope.feature")));
    }

    #[test]
    fn include_with_a_runtime_token_path_is_a_problem() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-runtime-token-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"<<name>>.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(problems.iter().any(|p| p.message.contains("literal")));
    }

    #[test]
    fn a_two_file_include_cycle_is_a_problem() {
        let dir =
            std::env::temp_dir().join(format!("bddkit-validate-cycle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.feature"),
            "Feature: a\n  Scenario: sa\n    Given I include \"b.feature\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("b.feature"),
            "Feature: b\n  Scenario: sb\n    Given I include \"a.feature\"\n",
        )
        .unwrap();
        let path = dir.join("a.feature");
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(
            problems.iter().any(|p| p.message.contains("cycle")),
            "{problems:?}"
        );
    }

    #[test]
    fn an_unknown_step_inside_an_included_scenario_is_a_problem_naming_the_included_file() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-unknown-step-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("target.feature"),
            "Feature: t\n  Scenario: only\n    Given this step does not exist\n",
        )
        .unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"target.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(
            problems.iter().any(|p| p.message.contains("unknown step")
                && p.message.contains("this step does not exist")
                && p.message.contains("target.feature")),
            "{problems:?}"
        );
    }

    #[test]
    fn include_of_a_valid_one_scenario_file_has_no_problem() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-valid-include-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("target.feature"),
            "Feature: f\n  Scenario: only\n    Given I am in debug mode\n",
        )
        .unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"target.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_nested_include_with_a_docstring_is_rejected_at_validation_time() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-nested-docstring-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("inner.feature"),
            "Feature: f\n  Scenario: only\n    Given I am in debug mode\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("middle.feature"),
            "Feature: f\n  Scenario: only\n    Given I include \"inner.feature\"\n      \"\"\"\n      not allowed\n      \"\"\"\n",
        )
        .unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"middle.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(
            problems
                .iter()
                .any(|p| p.message.contains("does not support a docstring")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_malformed_exports_tag_on_an_included_scenario_is_caught_at_validation_time() {
        let dir = std::env::temp_dir().join(format!(
            "bddkit-validate-malformed-exports-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("target.feature"),
            "Feature: f\n  @exports(a,,b)\n  Scenario: only\n    Given I am in debug mode\n",
        )
        .unwrap();
        let path = dir.join("caller.feature");
        std::fs::write(
            &path,
            "Feature: f\n  Scenario: s\n    Given I include \"target.feature\"\n",
        )
        .unwrap();
        let lf = crate::feature::load(&path).unwrap();
        let reg = crate::steps::Registry::new().unwrap();
        let filter = crate::feature::TagFilter::new(&[]);
        let problems = check(&[&lf], &reg, &filter);
        assert!(
            !problems.is_empty(),
            "expected a validation problem, got none"
        );
    }
}
