//! `@requires(env:NAME)` / `@requires(cmd:NAME)`: which requirements are not
//! met, decided once before the first request, and what a skipped row leaves
//! behind.

use super::RunContext;
use super::results::report_tags;
use crate::config::{Config, Environment};
use crate::feature::{
    ExpandedScenario, ExpandedStep, LoadedFeature, ScenarioRef, TagFilter, display_path, to_step,
};
use crate::report::{ScenarioResult, StepResult, StepStatus};
use crate::steps::{Registry, StepId, StepTarget};
use crate::validate::call_graph::{MAX_DEPTH, is_include};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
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

/// `env:NAME` or `cmd:NAME` of a well-formed `@requires(…)` tag.
pub(crate) fn declared(tag: &str) -> Option<String> {
    Some(match parse(tag)?.ok()? {
        Requirement::Env(name) => format!("env:{name}"),
        Requirement::Cmd(name) => format!("cmd:{name}"),
    })
}

/// Refuses a malformed tag anywhere in the file, `Examples` blocks included,
/// whatever is selected.
pub(crate) fn check_tags(lf: &LoadedFeature) -> Result<(), String> {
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

/// The requirements of the run that do not hold, and what follows the calls of
/// a row (`None` when the catalogs do not load: `run` and `doctor` report that
/// themselves).
#[derive(Debug, Default)]
pub struct Unmet {
    unmet: BTreeMap<Requirement, Missing>,
    calls: Option<Registry>,
}

/// The call of the caller's row that brought a requirement in: the step as
/// written there and its line.
#[derive(Debug, Clone)]
struct Via {
    step: String,
    line: usize,
}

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
        // A catalog that does not load is reported by `run` and `doctor`; here it
        // is empty, so calls that need no catalog still pass their requirements on.
        let templates = crate::templates::TemplateCatalog::load(&cfg.templates).unwrap_or_default();
        let macros = crate::macros::MacroCatalog::load(&cfg.macro_paths).unwrap_or_default();
        let calls = Registry::for_calls(macros, templates);
        Self::check(
            files,
            filter,
            &cfg.environment,
            path.as_deref(),
            Some(calls),
        )
    }

    /// Looks at every requirement a selected row carries, each one once.
    /// `path` is the process `PATH`; the `.env` layers do not reach it. A
    /// requirement of a template, a macro or an included scenario that a row
    /// calls is the row's own (`calls` finds them).
    pub fn check<'a>(
        files: impl IntoIterator<Item = &'a Arc<LoadedFeature>>,
        filter: &TagFilter,
        environment: &Environment,
        path: Option<&OsStr>,
        calls: Option<Registry>,
    ) -> Self {
        let mut wanted: BTreeMap<Requirement, BTreeSet<PathBuf>> = BTreeMap::new();
        for lf in files {
            for sc in lf.scenarios() {
                let rows = lf.expand(sc.scenario);
                let selected = rows
                    .iter()
                    .filter(|ex| lf.selects_row(filter, sc.scenario, ex));
                let wanted_by_rows =
                    selected.flat_map(|ex| requirements(calls.as_ref(), lf, sc, ex).into_keys());
                for requirement in wanted_by_rows {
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
        Self {
            unmet: unmet.collect(),
            calls,
        }
    }

    /// The reason of each requirement that does not hold, each once.
    pub fn reasons(&self) -> impl ExactSizeIterator<Item = &str> {
        self.unmet.values().map(|missing| missing.reason.as_str())
    }

    /// Each one as `env NAME` or `cmd NAME`, with what is known about it.
    pub fn iter(&self) -> impl Iterator<Item = (String, &Missing)> {
        self.unmet.iter().map(|(requirement, missing)| {
            let name = match requirement {
                Requirement::Env(name) => format!("env {name}"),
                Requirement::Cmd(name) => format!("cmd {name}"),
            };
            (name, missing)
        })
    }

    /// Why the row is skipped, `None` when it runs. Every unmet requirement is
    /// named, in a fixed order; one that a call brought in names the call.
    pub(crate) fn reason(
        &self,
        redactor: &crate::privacy::Redactor,
        lf: &LoadedFeature,
        sc: ScenarioRef<'_>,
        ex: &ExpandedScenario,
    ) -> Option<String> {
        if self.unmet.is_empty() {
            return None;
        }
        let reasons: Vec<String> = requirements(self.calls.as_ref(), lf, sc, ex)
            .into_iter()
            .filter_map(|(r, via)| {
                let reason = &self.unmet.get(&r)?.reason;
                let (Some(via), Some(calls)) = (via, &self.calls) else {
                    return Some(reason.clone());
                };
                let step = calls.display_text(&via.step, redactor);
                Some(format!(
                    "{reason} via \"{step}\", {}:{}",
                    display_path(&lf.path),
                    via.line
                ))
            })
            .collect();
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }
}

/// What a row needs: its own tags and those above it, and what its calls
/// need. A requirement written on the row wins over the same one inherited.
fn requirements(
    calls: Option<&Registry>,
    lf: &LoadedFeature,
    sc: ScenarioRef<'_>,
    ex: &ExpandedScenario,
) -> BTreeMap<Requirement, Option<Via>> {
    let mut found = BTreeMap::new();
    if let Some(calls) = calls {
        let base = lf.path.parent().unwrap_or(Path::new("."));
        // One visit per template, macro and included scenario for the whole
        // row: a catalog that fans out would otherwise be walked once per path.
        let mut seen = BTreeSet::new();
        for step in lf.background_steps(sc.rule).iter().chain(&ex.steps) {
            let mut reached = BTreeSet::new();
            follow(
                calls,
                &step.text,
                step.table.as_deref(),
                base,
                0,
                &mut seen,
                &mut reached,
            );
            for requirement in reached {
                found.entry(requirement).or_insert_with(|| {
                    Some(Via {
                        step: step.text.clone(),
                        line: step.line,
                    })
                });
            }
        }
    }
    for (tag, _) in lf.effective_tags(sc, ex.examples_line) {
        if let Some(Ok(requirement)) = parse(tag) {
            found.insert(requirement, None);
        }
    }
    found
}

/// The requirements a file's scenario carries, from its own, its rule's and
/// its feature's tags.
fn tagged<'a>(
    lf: &'a LoadedFeature,
    sc: ScenarioRef<'a>,
) -> impl Iterator<Item = Requirement> + 'a {
    lf.effective_tags(sc, None)
        .into_iter()
        .filter_map(|(tag, _)| parse(tag)?.ok())
}

/// What a step calls, transitively, through templates, macros and `I include`.
/// `base` is the folder of the file the step is written in. A call that does
/// not resolve ends the walk there: `run` reports it where it happens.
// ponytail: every row walks its calls again and re-parses its includes;
// memoize the requirement set per node if `list` over a big Outline is slow.
fn follow(
    calls: &Registry,
    text: &str,
    table: Option<&[Vec<String>]>,
    base: &Path,
    depth: usize,
    seen: &mut BTreeSet<String>,
    found: &mut BTreeSet<Requirement>,
) {
    if depth >= MAX_DEPTH {
        return;
    }
    let Ok(Some((target, caps))) = calls.find(text) else {
        return;
    };
    let key = match target {
        StepTarget::Template(index) => format!("template {index}"),
        StepTarget::Macro(index) => format!("macro {index}"),
        _ => format!("{}\0{caps:?}\0{}", base.display(), table.is_some()),
    };
    if !seen.insert(key) {
        return;
    }
    let folder = |file: &Path| {
        file.parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    };
    match target {
        StepTarget::Template(index) => {
            let def = calls.template_def(index);
            found.extend(tagged(def.feature(), def.scenario()));
            let base = folder(&def.file);
            for step in def.background().iter().chain(&def.body().steps) {
                let table = step.table.as_deref();
                follow(calls, &step.text, table, &base, depth + 1, seen, found);
            }
        }
        StepTarget::Macro(index) => {
            let def = calls.macro_def(index);
            let base = folder(&def.source);
            for step in &def.body {
                follow(calls, &step.text, None, &base, depth + 1, seen, found);
            }
        }
        StepTarget::Builtin { id, .. } if is_include(id) => {
            let name = (id == StepId::IncludeScenario).then(|| caps[1].as_str());
            if crate::include::check_literal(&caps[0]).is_err() {
                return;
            }
            let Ok(path) = crate::include::resolve(&caps[0], base) else {
                return;
            };
            let Ok(file) = crate::feature::load(&path) else {
                return;
            };
            let Ok(sc) = crate::include::select_scenario(&file, name) else {
                return;
            };
            found.extend(tagged(&file, sc));
            let base = folder(&path);
            // As the include runs it: a one-row Outline is substituted, so a call
            // written as `<column>` is found. With `with:` the value is a runtime
            // slot, which no template name matches.
            let body = crate::include::build_scenario(sc.scenario, table).map_or_else(
                |_| sc.scenario.steps.iter().map(to_step).collect(),
                |e| e.steps,
            );
            for step in file.background_steps(sc.rule).iter().chain(&body) {
                let table = step.table.as_deref();
                follow(calls, &step.text, table, &base, depth + 1, seen, found);
            }
        }
        StepTarget::Builtin { .. } | StepTarget::Plugin { .. } => {}
    }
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
