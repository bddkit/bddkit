//! The plugins' failure contexts of a failing step.

use super::RunContext;
use crate::failure::StepError;
use crate::plugin::failure_context::context_dumps;
use crate::world::World;

/// What the plugins add to a failing step's dump: the context of every handle
/// the scenario dispatched to, in first-use order. The failing reply's own
/// handle is left out when the reply already showed something in the dump, and
/// asked like any other when it showed nothing (an assertion that sent no
/// request). Called here, once, with the innermost step's error, so a macro or
/// an include shows each context once.
pub(super) async fn failure_contexts(
    world: &World,
    ctx: &RunContext,
    error: &StepError,
) -> Vec<String> {
    // An interrupt's cleanup may already have dropped the handles.
    let Some(plugins) = ctx.plugins.clone().filter(|_| !ctx.interrupted()) else {
        return Vec::new();
    };
    let covered = error.handle.filter(|_| !error.diagnostics.is_empty());
    let handles: Vec<_> = world
        .plugins
        .scenario_handles()
        .iter()
        .copied()
        .filter(|handle| Some(*handle) != covered)
        .collect();
    if handles.is_empty() {
        return Vec::new();
    }
    let Ok(replies) = tokio::task::spawn_blocking(move || plugins.failure_contexts(&handles)).await
    else {
        return vec!["failure context unavailable: the plugin task failed".to_string()];
    };
    context_dumps(replies, &world.redactor)
}
