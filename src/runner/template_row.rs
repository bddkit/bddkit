//! The start of a template row run on its own: the row is the call's
//! arguments, bound in a fresh variable scope before the Background runs.

use super::template_call::{bind_parameter, exports};
use crate::failure::FailureKind;
use crate::feature::{ExpandedScenario, LoadedFeature, TemplateRow};
use crate::vars::{VarStack, interpolate_with};
use crate::world::World;

/// Replaces the scenario's variables with the row's parameters. Every cell is
/// interpolated in an empty scope, so functions work and variables do not
/// exist, not even the parameters bound before it; then each `secret` value is
/// registered, then the values are checked, then bound. The failure is the
/// scenario's, with the steps after it skipped.
pub(super) fn bind(
    world: &mut World,
    ex: &ExpandedScenario,
    failure: &mut Option<(String, FailureKind)>,
) {
    if let (Some(row), None) = (&ex.template, &*failure) {
        *failure = bind_row(world, row);
    }
}

fn bind_row(world: &mut World, row: &TemplateRow) -> Option<(String, FailureKind)> {
    let mut fresh = VarStack::new();
    fresh.set_redactor(world.vars.redactor());
    world.vars = fresh;
    let generator = std::sync::Arc::clone(&world.generator);
    let empty = VarStack::new();
    let mut values = Vec::new();
    let mut failed = None;
    for param in &row.compiled.params {
        let Some((_, cell)) = row.cells.iter().find(|(column, _)| *column == param.name) else {
            continue;
        };
        match interpolate_with(cell, &empty, &generator, &mut Vec::new()) {
            Ok(value) => values.push((param, value)),
            Err(message) => {
                failed = Some(message);
                break;
            }
        }
    }
    let mut doc = None;
    if let Some((name, cell)) = row
        .docstring
        .as_ref()
        .and_then(|name| row.cells.iter().find(|(column, _)| column == name))
    {
        match interpolate_with(cell, &empty, &generator, &mut Vec::new()) {
            Ok(value) => doc = Some((name, value)),
            Err(message) => failed = failed.or(Some(message)),
        }
    }
    let mut imported = Vec::new();
    for name in &row.imports {
        let Some((_, cell)) = row.cells.iter().find(|(column, _)| column == name) else {
            continue;
        };
        match interpolate_with(cell, &empty, &generator, &mut Vec::new()) {
            Ok(value) => imported.push((name, value)),
            Err(message) => failed = failed.or(Some(message)),
        }
    }
    for (param, value) in &values {
        if param.ty.secret {
            world.redactor.secret(value);
        }
    }
    let checked = values
        .iter()
        .try_for_each(|(param, value)| param.check(value));
    if let Some(message) = failed.or(checked.err()) {
        let text = format!("  template row\n{message}");
        return Some((world.redactor.mask(&text), FailureKind::Input));
    }
    for (param, value) in values {
        bind_parameter(world, param, value);
    }
    for (name, value) in imported {
        world.vars.set(name, value);
    }
    if let Some((name, value)) = doc {
        world.vars.set(name, value);
    }
    None
}

/// What a call does after the steps: every declared `@exports` must be set,
/// or the row fails as the call would.
pub(super) fn check_exports(
    world: &World,
    lf: &LoadedFeature,
    scenario: &gherkin::Scenario,
    ex: &ExpandedScenario,
    failure: &mut Option<(String, FailureKind)>,
) {
    if ex.template.is_none() || failure.is_some() {
        return;
    }
    let names = crate::feature::exports_of(lf, scenario).unwrap_or_default();
    if let Err(error) =
        // No parameters to skip: a row returns nothing, it only checks the names are set.
        exports(world, &names, &scenario.name, &[])
    {
        *failure = Some((world.redactor.mask(&error.message), error.kind));
    }
}
