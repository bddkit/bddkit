//! What a call ran, for `step_started`: an include loaded early, and a macro's definition.

use super::Resolved;
use crate::events::{Definition, Matched};
use crate::steps::{Registry, StepId, StepTarget};

/// Loaded before `step_started`; a load error stays in `Resolved.include` for
/// `run_include` to raise, after its own checks.
pub(super) struct LoadedInclude {
    pub(super) resolved: std::path::PathBuf,
    pub(super) included: crate::feature::LoadedFeature,
    /// The line of the selected scenario.
    pub(super) line: usize,
}

/// Loads the file of an include step; `None` for any other step.
pub(super) fn load_if_include(
    target: StepTarget,
    caps: &[String],
    source: &std::path::Path,
) -> Option<Result<LoadedInclude, String>> {
    match target {
        StepTarget::Builtin {
            id: id @ (StepId::Include | StepId::IncludeScenario),
            ..
        } => Some(load_include(id, caps, source)),
        _ => None,
    }
}

fn load_include(
    id: StepId,
    caps: &[String],
    source: &std::path::Path,
) -> Result<LoadedInclude, String> {
    let base_dir = source.parent().map_or_else(
        || std::path::PathBuf::from("."),
        std::path::Path::to_path_buf,
    );
    crate::include::check_literal(&caps[0])?;
    let resolved = crate::include::resolve(&caps[0], &base_dir)?;
    let included = crate::feature::load(&resolved).map_err(|e| e.to_string())?;
    let name = (id == StepId::IncludeScenario).then(|| caps[1].as_str());
    let line = crate::include::select_scenario(&included, name)?
        .scenario
        .position
        .line;
    Ok(LoadedInclude {
        resolved,
        included,
        line,
    })
}

impl Resolved {
    /// What the step resolved to, for `step_started`.
    pub(super) fn matched(&self, reg: &Registry) -> Matched {
        let definition = match (&self.target, &self.include) {
            (StepTarget::Macro(index), _) => {
                let def = reg.macro_def(*index);
                Some(Definition::new("macro", &def.source, def.line))
            }
            (StepTarget::Template(index), _) => {
                let def = reg.template_def(*index);
                Some(Definition::new("template", &def.file, def.line))
            }
            (_, Some(Ok(loaded))) => {
                Some(Definition::new("include", &loaded.resolved, loaded.line))
            }
            _ => None,
        };
        Matched {
            target: self.target,
            definition,
        }
    }
}
