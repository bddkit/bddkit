//! The runner's FFI calls at the edges of a scenario and of a file: the reset
//! before it and the end hooks after it.

use super::RunContext;
use crate::failure::FailureKind;
use crate::plugin::library::Hook;
use crate::world::World;

/// The FFI half of the scenario reset. It is here rather than in
/// `World::reset_scenario` because the call is blocking and this is the async
/// context that can hand it to `spawn_blocking`; runs with no plugin loaded
/// pay nothing.
///
/// A reset that fails is this scenario's failure, exactly as a failing
/// Background step would be: running its steps against state the plugin could
/// not clear is how a suite goes green for the wrong reason.
pub(super) async fn reset_failure(
    world: &World,
    ctx: &RunContext,
) -> Option<(String, FailureKind)> {
    let plugins = ctx.plugins.clone()?;
    // Only what THIS file has touched. A file with no plugin steps has an
    // empty list and does no work here at all.
    let handles = world.plugins.to_reset();
    if handles.is_empty() {
        return None;
    }
    let text = match tokio::task::spawn_blocking(move || plugins.reset_instances(&handles)).await {
        Ok(result) => format!("  scenario reset\n{}", result.err()?),
        Err(error) => format!("  scenario reset\nthe plugin reset task failed: {error}"),
    };
    Some((world.redactor.mask(&text), FailureKind::Reset))
}

/// Runs `hook` for the handles it concerns, hands every file it returned to
/// the event stream and keeps what went wrong as warnings of the file: they
/// are printed with the file's output, masked with its redactor, and never
/// fail a scenario. `line` is the scenario's line for `scenario_end`.
///
/// Nothing is called once the run is interrupted: the interrupt's own cleanup
/// owns the instances then.
pub(super) async fn run(world: &mut World, ctx: &RunContext, hook: Hook, line: Option<usize>) {
    let Some(plugins) = ctx.plugins.clone().filter(|_| !ctx.interrupted()) else {
        return;
    };
    // The scenario's own handles, or every instance the file has used.
    let handles = match hook {
        Hook::ScenarioEnd => world.plugins.scenario_handles().to_vec(),
        Hook::FileEnd => world.plugins.to_reset(),
    };
    let handles: Vec<_> = handles
        .into_iter()
        .filter(|(lib, _)| plugins.exports_hook(hook, *lib))
        .collect();
    if handles.is_empty() {
        return;
    }
    let artifacts = std::sync::Arc::clone(&world.artifacts);
    let called =
        tokio::task::spawn_blocking(move || plugins.end_hooks(hook, &handles, &artifacts)).await;
    let Ok(calls) = called else {
        world.hook_warnings.push(
            world
                .redactor
                .mask(&format!("{}: the plugin task failed", hook.name())),
        );
        return;
    };
    let place = line.map_or_else(String::new, |line| format!(" at line {line}"));
    for call in calls {
        let named = format!("{}{place} of {} {}", hook.name(), call.group, call.instance);
        let (media, mut warnings) = match call.reply {
            Ok(raw) => crate::plugin::reply::absorb_hook(&raw, &world.redactor, &call.instance),
            Err(error) => (Vec::new(), vec![error]),
        };
        for item in &media {
            warnings.extend(world.trace.media(
                &world.artifacts,
                hook == Hook::ScenarioEnd,
                (&call.group, &call.instance),
                &call.dir,
                item,
            ));
        }
        for why in warnings {
            world
                .hook_warnings
                .push(world.redactor.mask(&format!("{named}: {why}")));
        }
    }
}
