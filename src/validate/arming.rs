//! `hold` and `within` armed one after the other is refused before the run:
//! the second would silently replace the first. Each selected scenario is
//! walked in run order, through every call, until an assertion takes the
//! prefix.

use super::{Problem, call_graph};
use crate::feature::{ExpandedStep, LoadedFeature, TagFilter, display_path};
use crate::polling::PollMode;
use crate::steps::{Registry, StepId, StepKind, StepTarget};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Problems of this kind. Give it only files the step check passed: the
/// walk relies on every call resolving and on the call graph having no cycle.
pub(super) fn check(
    features: &[&LoadedFeature],
    reg: &Registry,
    filter: &TagFilter,
) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut seen = Seen::new();
    for lf in features {
        let base = lf.path.parent().unwrap_or(Path::new("."));
        for steps in selected_scenarios(lf, filter) {
            let mut pending = None;
            let Some((line, message)) = steps.iter().find_map(|step| {
                let message = walk(reg, step, base, &mut pending, &mut seen).err()?;
                Some((step.line, message))
            }) else {
                continue;
            };
            // A Background conflict repeats for every scenario.
            let repeated =
                |p: &Problem| p.file == lf.path && p.line == line && p.message == message;
            if !problems.iter().any(repeated) {
                problems.push(Problem {
                    file: lf.path.clone(),
                    line,
                    message,
                });
            }
        }
    }
    problems
}

/// The steps of each selected scenario or row, Background first, in run order.
fn selected_scenarios(lf: &LoadedFeature, filter: &TagFilter) -> Vec<Vec<ExpandedStep>> {
    let mut all = Vec::new();
    for found in lf.scenarios() {
        for row in lf.expand(found.scenario) {
            if lf.selects_row(filter, found.scenario, &row) {
                let mut steps = lf.background_steps(found.rule);
                steps.extend(row.steps);
                all.push(steps);
            }
        }
    }
    all
}

/// What a call turned a prefix into, per call as written, place it was written
/// from, its table and the prefix on entry: without it a macro tree that fans
/// out is walked once per path through it.
type Seen = HashMap<CallKey, Option<PollMode>>;
type CallKey = (String, PathBuf, Option<Vec<Vec<String>>>, Option<PollMode>);

/// Every step, a call or not, is walked once per `CallKey`; a failure is not
/// kept, it ends the walk.
fn walk(
    reg: &Registry,
    step: &ExpandedStep,
    base: &Path,
    pending: &mut Option<PollMode>,
    seen: &mut Seen,
) -> Result<(), String> {
    let key = (
        step.text.clone(),
        base.to_path_buf(),
        step.table.clone(),
        *pending,
    );
    if let Some(after) = seen.get(&key) {
        *pending = *after;
        return Ok(());
    }
    follow(reg, step, base, pending, seen)?;
    seen.insert(key, *pending);
    Ok(())
}

/// What one step does to the armed prefix: arms it, takes it, leaves it, or,
/// for a call, whatever its steps do.
fn follow(
    reg: &Registry,
    step: &ExpandedStep,
    base: &Path,
    pending: &mut Option<PollMode>,
    seen: &mut Seen,
) -> Result<(), String> {
    let Ok(Some((target, caps))) = reg.find(&step.text) else {
        return Ok(());
    };
    match target {
        StepTarget::Builtin { id, .. } if call_graph::is_include(id) => {
            let scenario = (id == StepId::IncludeScenario).then(|| caps[1].as_str());
            let path = crate::include::resolve(&caps[0], base)?;
            let included = crate::feature::load(&path).map_err(|e| e.to_string())?;
            let found = crate::include::select_scenario(&included, scenario)?;
            let body = crate::include::build_scenario(found.scenario, step.table.as_deref())?;
            let mut steps = included.background_steps(found.rule);
            steps.extend(body.steps);
            walk_body(reg, &steps, &path, pending, seen)?;
        }
        StepTarget::Builtin { id, kind } => {
            let mode = match id {
                StepId::ExpectEventually | StepId::ExpectWithin | StepId::ExpectWithinEvery => {
                    PollMode::Within
                }
                StepId::ExpectHold | StepId::ExpectHoldEvery => PollMode::Hold,
                _ => {
                    if matches!(kind, StepKind::Assertion { .. }) {
                        *pending = None;
                    }
                    return Ok(());
                }
            };
            if let Some(armed) = pending.replace(mode)
                && armed != mode
            {
                return Err(format!(
                    "{:?} follows a `{}` prefix that no assertion has taken: `hold` and `within` cannot both be armed for one assertion",
                    step.text,
                    armed.as_str()
                ));
            }
        }
        StepTarget::Plugin { kind, .. } => {
            if matches!(kind, StepKind::Assertion { .. }) {
                *pending = None;
            }
        }
        StepTarget::Macro(index) => {
            let definition = reg.macro_def(index);
            // A macro body step has no line of its own.
            let steps: Vec<ExpandedStep> = definition
                .body
                .iter()
                .map(|body| ExpandedStep {
                    keyword: String::new(),
                    text: body.text.clone(),
                    line: definition.line,
                    docstring: None,
                    table: None,
                })
                .collect();
            walk_body(reg, &steps, &definition.source, pending, seen)?;
        }
        StepTarget::Template(index) => {
            let definition = reg.template_def(index);
            let mut steps = definition.background().clone();
            steps.extend(definition.body().steps.clone());
            walk_body(reg, &steps, &definition.file, pending, seen)?;
        }
    }
    Ok(())
}

/// The steps a call runs, from `file`; a conflict names where in it.
fn walk_body(
    reg: &Registry,
    steps: &[ExpandedStep],
    file: &Path,
    pending: &mut Option<PollMode>,
    seen: &mut Seen,
) -> Result<(), String> {
    let base = file.parent().unwrap_or(Path::new("."));
    for step in steps {
        walk(reg, step, base, pending, seen)
            .map_err(|e| format!("{}:{}: {e}", display_path(file), step.line))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::feature::{LoadedFeature, TagFilter};
    use crate::macros::MacroCatalog;
    use crate::steps::Registry;
    use std::path::PathBuf;

    const HOLD: &str = "I expect the next assertion to hold for 1 seconds";
    const WITHIN: &str = "I expect the next assertion to pass within 1 seconds";
    const EVENTUALLY: &str = "I expect the next assertion to pass eventually";
    const CHECK: &str = "variable \"a\" should be equal to \"1\"";

    /// The problems of one feature file written next to `dir`'s files.
    fn problems(dir: &std::path::Path, body: &str) -> Vec<String> {
        let lf = LoadedFeature::from_text(dir.join("t.feature"), &format!("Feature: f\n{body}"))
            .expect("gherkin parses");
        let macros = dir.join("macros.yaml");
        let catalog = if macros.exists() {
            MacroCatalog::load(&[macros]).expect("macros load")
        } else {
            MacroCatalog::default()
        };
        let registry = Registry::with_macros(catalog).expect("registry builds");
        crate::validate::check(&[&lf], &registry, &TagFilter::new(&[]))
            .into_iter()
            .map(|p| format!("{}: {}", p.line, p.message))
            .collect()
    }

    fn scenario(steps: &[&str]) -> String {
        let body = steps.join("\n    Given ");
        format!("  Scenario: s\n    Given {body}\n")
    }

    #[test]
    fn the_two_families_cannot_be_armed_together_in_either_order() {
        let dir = PathBuf::from(".");
        for steps in [
            [HOLD, WITHIN, CHECK].as_slice(),
            &[WITHIN, HOLD, CHECK],
            &[EVENTUALLY, HOLD, CHECK],
            &[HOLD, "I am in debug mode", WITHIN, CHECK],
        ] {
            let found = problems(&dir, &scenario(steps));
            assert_eq!(found.len(), 1, "{steps:?}: {found:?}");
            assert!(found[0].contains("cannot both be armed"), "{found:?}");
        }
    }

    #[test]
    fn one_family_twice_or_an_assertion_between_is_accepted() {
        let dir = PathBuf::from(".");
        for steps in [
            [HOLD, HOLD, CHECK].as_slice(),
            &[WITHIN, EVENTUALLY, CHECK],
            &[HOLD, CHECK, WITHIN, CHECK],
        ] {
            assert_eq!(
                problems(&dir, &scenario(steps)),
                Vec::<String>::new(),
                "{steps:?}"
            );
        }
    }

    #[test]
    fn a_dangling_prefix_does_not_reach_the_next_scenario() {
        let body = format!("{}{}", scenario(&[HOLD]), scenario(&[WITHIN, CHECK]));

        assert_eq!(problems(&PathBuf::from("."), &body), Vec::<String>::new());
    }

    #[test]
    fn a_background_prefix_is_reported_once() {
        let body = format!(
            "  Background:\n    Given {HOLD}\n{}{}",
            scenario(&[WITHIN, CHECK]),
            scenario(&[CHECK])
        );

        let found = problems(&PathBuf::from("."), &body);
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn a_prefix_is_followed_through_a_macro_and_an_include() {
        let dir = std::env::temp_dir().join(format!("bddkit-arming-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(
            dir.join("macros.yaml"),
            format!("- step: I arm it\n  do: [\"{WITHIN}\"]\n"),
        )
        .expect("write macros");
        std::fs::write(
            dir.join("inc.feature"),
            format!("Feature: inc\n{}", scenario(&[WITHIN])),
        )
        .expect("write include");

        for (call, inner) in [
            ("I arm it", "macros.yaml:1: "),
            ("I include \"inc.feature\"", "inc.feature:3: "),
        ] {
            let found = problems(&dir, &scenario(&[HOLD, call, CHECK]));
            assert_eq!(found.len(), 1, "{call}: {found:?}");
            assert!(found[0].starts_with("4: "), "{found:?}");
            assert!(found[0].contains(inner), "{found:?}");
        }
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
