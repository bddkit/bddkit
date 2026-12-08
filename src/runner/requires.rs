//! `@requires(env:NAME)` / `@requires(cmd:NAME)`: which requirements are not
//! met, decided once before the first request, and what a skipped row leaves
//! behind.

use super::RunContext;
use super::results::report_tags;
use crate::config::{Config, Environment};
use crate::feature::{
    ExpandedScenario, ExpandedStep, LoadedFeature, ScenarioRef, TagFilter, display_path,
};
use crate::report::{ScenarioResult, StepResult, StepStatus};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Requirement {
    Env(String),
    Cmd(String),
}

/// `None` for any other tag. A bare `@requires` is an ordinary tag, as a bare
/// `@serial` is.
fn parse(tag: &str) -> Option<Result<Requirement, String>> {
    let argument = tag.strip_prefix("requires(")?.strip_suffix(')')?;
    let requirement = match argument.split_once(':') {
        Some(("env", name)) if !name.is_empty() => Requirement::Env(name.into()),
        Some(("cmd", name)) if !name.is_empty() && !name.contains(['/', '\\']) => {
            Requirement::Cmd(name.into())
        }
        _ => {
            return Some(Err(format!(
                "tag @{tag} — the argument must be env:<name> or cmd:<program name>"
            )));
        }
    };
    Some(Ok(requirement))
}

/// Refuses a malformed tag anywhere in the file, `Examples` blocks included,
/// whatever is selected.
pub(super) fn check_tags(lf: &LoadedFeature) -> Result<(), String> {
    let feature = lf.feature.position.line;
    let rules = lf.feature.rules.iter().map(|r| r.position.line);
    let scenarios = lf.scenarios().flat_map(|r| {
        let blocks = r.scenario.examples.iter().map(|e| e.position.line);
        std::iter::once(r.scenario.position.line).chain(blocks)
    });
    for line in std::iter::once(feature).chain(rules).chain(scenarios) {
        for (tag, _) in lf.own_tags(line) {
            if let Some(Err(message)) = parse(tag) {
                return Err(format!("{}: {message}", display_path(&lf.path)));
            }
        }
    }
    Ok(())
}

/// The requirements of the run that do not hold.
#[derive(Debug, Default)]
pub struct Unmet(BTreeMap<Requirement, Missing>);

/// Why a requirement does not hold, and the files with a selected row that has it.
#[derive(Debug)]
pub struct Missing {
    pub reason: String,
    /// The reason without the requirement it names.
    pub state: &'static str,
    pub files: BTreeSet<PathBuf>,
}

impl Unmet {
    /// [`Unmet::check`] against what this process and the config see.
    pub fn for_config<'a>(
        files: impl IntoIterator<Item = &'a Arc<LoadedFeature>>,
        filter: &TagFilter,
        cfg: &Config,
    ) -> Self {
        let path = std::env::var_os("PATH");
        Self::check(files, filter, &cfg.environment, path.as_deref())
    }

    /// Looks at every requirement a selected row carries, each one once.
    /// `path` is the process `PATH`; the `.env` layers do not reach it.
    pub fn check<'a>(
        files: impl IntoIterator<Item = &'a Arc<LoadedFeature>>,
        filter: &TagFilter,
        environment: &Environment,
        path: Option<&OsStr>,
    ) -> Self {
        let mut wanted: BTreeMap<Requirement, BTreeSet<PathBuf>> = BTreeMap::new();
        for lf in files {
            for sc in lf.scenarios() {
                let rows = lf.expand(sc.scenario);
                let selected = rows
                    .iter()
                    .filter(|ex| lf.selects_row(filter, sc.scenario, ex));
                for requirement in selected.flat_map(|ex| requirements(lf, sc, ex)) {
                    wanted
                        .entry(requirement)
                        .or_default()
                        .insert(lf.path.clone());
                }
            }
        }
        let unmet = wanted.into_iter().filter_map(|(requirement, files)| {
            let (met, kind, name, state) = match &requirement {
                Requirement::Env(name) => (environment.get(name).is_some(), "env", name, "not set"),
                Requirement::Cmd(name) => (
                    crate::external::on_path(name, path),
                    "cmd",
                    name,
                    "not found",
                ),
            };
            let reason = (!met).then(|| format!("requires {kind} {name} ({state})"))?;
            Some((
                requirement,
                Missing {
                    reason,
                    state,
                    files,
                },
            ))
        });
        Self(unmet.collect())
    }

    /// The reason of each requirement that does not hold, each once.
    pub fn reasons(&self) -> impl ExactSizeIterator<Item = &str> {
        self.0.values().map(|missing| missing.reason.as_str())
    }

    /// Each one as `env NAME` or `cmd NAME`, with what is known about it.
    pub fn iter(&self) -> impl Iterator<Item = (String, &Missing)> {
        self.0.iter().map(|(requirement, missing)| {
            let name = match requirement {
                Requirement::Env(name) => format!("env {name}"),
                Requirement::Cmd(name) => format!("cmd {name}"),
            };
            (name, missing)
        })
    }

    /// Why the row is skipped, `None` when it runs. Every unmet requirement is
    /// named, in a fixed order.
    pub(crate) fn reason(
        &self,
        lf: &LoadedFeature,
        sc: ScenarioRef<'_>,
        ex: &ExpandedScenario,
    ) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        let reasons: Vec<&str> = requirements(lf, sc, ex)
            .iter()
            .filter_map(|r| self.0.get(r).map(|missing| missing.reason.as_str()))
            .collect();
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }
}

fn requirements(
    lf: &LoadedFeature,
    sc: ScenarioRef<'_>,
    ex: &ExpandedScenario,
) -> BTreeSet<Requirement> {
    lf.effective_tags(sc, ex.examples_line)
        .into_iter()
        .filter_map(|(tag, _)| parse(tag)?.ok())
        .collect()
}

/// The result of a row that did not run: every step it would have run, as
/// `skipped`. Not masked here: `run_file`'s final pass does that.
pub(super) fn skipped(
    ctx: &RunContext,
    redactor: &crate::privacy::Redactor,
    lf: &LoadedFeature,
    sc: ScenarioRef<'_>,
    ex: &ExpandedScenario,
    background: &[ExpandedStep],
    reason: String,
) -> ScenarioResult {
    let steps = background
        .iter()
        .chain(&ex.steps)
        .map(|step| StepResult {
            keyword: step.keyword.clone(),
            text: ctx.reg.display_text(&step.text, redactor).into_owned(),
            line: step.line,
            status: StepStatus::Skipped,
            duration: Duration::ZERO,
            warnings: Vec::new(),
        })
        .collect();
    ScenarioResult {
        name: ex.name.clone(),
        line: ex.line,
        description: lf.description(ex.line).unwrap_or("").to_string(),
        tags: report_tags(redactor, lf.effective_tags(sc, ex.examples_line)),
        failure: None,
        failure_kind: None,
        skipped: Some(reason),
        steps,
        duration: Duration::ZERO,
    }
}
