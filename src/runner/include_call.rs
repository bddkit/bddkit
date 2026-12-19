//! The two halves of an include that cross the variable swap: the `with:` values
//! read in the caller's scope, and the exports handed back to it.

use crate::failure::StepError;
use crate::feature::ExpandedStep;
use crate::unique::Generator;
use crate::vars::interpolate;
use crate::world::World;

/// The `with:` table of an include as `(name, value)` pairs, interpolated in
/// the CALLER's scope, before the variables are swapped. The shape (exactly
/// one data row) is already guaranteed by `include::build_scenario`.
pub(super) fn include_with_values(
    world: &World,
    caller_step: &ExpandedStep,
    generator: &Generator,
) -> Result<Vec<(String, String)>, StepError> {
    let Some(table) = &caller_step.table else {
        return Ok(Vec::new());
    };
    let [header, row] = table.as_slice() else {
        unreachable!("build_scenario already validated exactly one data row")
    };
    let mut out = Vec::with_capacity(header.len());
    for (name, raw) in header.iter().zip(row.iter()) {
        let value = interpolate(raw, &world.vars, generator).map_err(StepError::input)?;
        out.push((name.clone(), value));
    }
    Ok(out)
}

/// The variables an include exports, renamed with the call-site prefix: it
/// renames every exported variable to `<p>_<name>` as it crosses back into the
/// caller's scope — this is what lets two includes of the same flow (e.g.
/// registering a buyer and a seller) coexist without the second overwriting
/// the first.
pub(super) fn include_exports(
    world: &World,
    exports: &[String],
    prefix: Option<&str>,
    path_literal: &str,
) -> Result<Vec<(String, String)>, StepError> {
    let apply_prefix = |name: String| match prefix {
        Some(p) => format!("{p}_{name}"),
        None => name,
    };
    let mut resolved_exports = Vec::new();
    for name in exports {
        if let Some(glob_prefix) = name.strip_suffix('*') {
            for (k, v) in world.vars.all_vars() {
                if k.starts_with(glob_prefix) {
                    resolved_exports.push((apply_prefix(k), v));
                }
            }
        } else if let Some(v) = world.vars.get(name) {
            resolved_exports.push((apply_prefix(name.clone()), v.to_string()));
        } else {
            return Err(StepError::input(format!(
                "I include {path_literal:?}: declared export {name:?}, but the variable is not set"
            )));
        }
    }
    Ok(resolved_exports)
}
