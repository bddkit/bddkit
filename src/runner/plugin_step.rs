//! A step served by a plugin: one dispatch, or several under an armed
//! eventual-assertion modifier.

use super::{Args, DispatchRequest, Options, OptionsJson, PollMode, Polling, Status};
use crate::failure::{FailureKind, StepError};
use crate::feature::ExpandedStep;
use crate::steps::Registry;
use crate::world::World;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Which step of which plugin library a plugin step is.
#[derive(Clone, Copy)]
pub(super) struct Target {
    pub(super) lib: usize,
    pub(super) step_index: usize,
    pub(super) assertion: bool,
}

/// What stays the same across the attempts of one plugin step.
struct PluginCall<'a> {
    plugins: Arc<crate::plugin::Plugins>,
    target: Target,
    args: &'a Args,
    group: String,
    instance: String,
    /// A `per_worker` instance belongs to this file, so this file both creates
    /// and drops it; a `shared` one is only borrowed.
    per_worker: bool,
    /// Resolved once per plugin step rather than per attempt: the path is
    /// constant for the file, and `Workspace` caches the `create_dir_all`
    /// after the first call.
    workspace_dir: String,
    source_dir: String,
    wants_vars: bool,
}

/// What changes across the attempts: the options in force, the layer they came
/// from, the polling that an armed modifier started and the attempts so far.
struct Retry<'a> {
    effective: Options,
    layer: Option<crate::options::OptionsLayer>,
    polling: Option<Polling<'a>>,
    attempts: u64,
}

/// One plugin reply, read once: everything it revealed is registered and its
/// output printed.
struct Reply {
    result: crate::plugin::abi::DispatchResult,
    shown: Vec<crate::plugin::reply::Shown>,
    blamed: Option<(usize, u64)>,
    class: Option<FailureKind>,
}

impl Reply {
    /// The failing reply's diagnostics ride on the error, apart from its text.
    fn failure(&self, world: &World, error: StepError) -> StepError {
        error
            .with_diagnostics(crate::plugin::reply::dumps(&self.shown, &world.redactor))
            .with_handle(self.blamed)
    }
}

/// A step served by a plugin, dispatched once, or again for as long as an
/// armed modifier asks: `within` while it answers `not_yet`, `hold` while it
/// passes.
pub(super) async fn run(
    world: &mut World,
    reg: &Registry,
    step: &ExpandedStep,
    source: &std::path::Path,
    target: Target,
    args: &Args,
) -> Result<(), StepError> {
    let Some(plugins) = world.plugins.plugins().cloned() else {
        return Err(StepError::plugin(
            "this step is served by a plugin, but no plugin is loaded",
        ));
    };
    let group = plugins
        .group_of_step(target.lib, target.step_index)
        .to_string();
    let instance = world
        .plugins
        .current(&group)
        .map_err(StepError::input)?
        .to_string();
    let base = plugins
        .options_for(&group, &instance)
        .map_err(StepError::input)?
        .clone();

    // Only an assertion consumes an armed eventual-assertion
    // modifier; an action leaves it for the assertion that follows.
    let layer = if target.assertion {
        world.take_options()
    } else {
        None
    };
    let effective = match &layer {
        Some((_, layer)) => base.apply(layer).map_err(StepError::input)?,
        None => base,
    };
    let shown = reg.display_text(&step.text, &world.redactor);
    let polling = layer
        .as_ref()
        .map(|(mode, _)| Polling::new(&shown, &effective.polling, *mode));
    let call = PluginCall {
        per_worker: plugins.is_per_worker(target.lib),
        workspace_dir: world
            .workspace_dir()
            .map_err(StepError::plugin)?
            .display()
            .to_string(),
        wants_vars: reg
            .plugin_step(target.lib, target.step_index)
            .is_some_and(|spec| spec.wants_vars),
        source_dir: crate::validate::source_dir(
            source.parent().unwrap_or(std::path::Path::new("")),
        ),
        plugins,
        target,
        args,
        group,
        instance,
    };
    let mut retry = Retry {
        effective,
        layer: layer.map(|(_, layer)| layer),
        polling,
        attempts: 0,
    };
    loop {
        let checked = tokio::time::Instant::now();
        // A held pass that does not end the period. Asked before the check,
        // see `Polling::is_last`.
        let keep = matches!(&retry.polling, Some(p) if p.mode == PollMode::Hold && !p.is_last());
        let outcome = attempt(world, &call, &mut retry, keep).await;
        match outcome {
            Ok(false) => {}
            Ok(true) => return Ok(()),
            // Whatever went wrong under `hold` ends it.
            Err(error) => {
                let Some(polling) = retry.polling.as_ref().filter(|p| p.mode == PollMode::Hold)
                else {
                    return Err(error);
                };
                let n = retry.attempts + 1;
                world.trace.attempt(n, &error.message);
                return Err(polling.broken(checked, n, error));
            }
        }
    }
}

/// One dispatch and what its reply means for the step, see `settle`.
async fn attempt(
    world: &mut World,
    call: &PluginCall<'_>,
    retry: &mut Retry<'_>,
    keep: bool,
) -> Result<bool, StepError> {
    let reply = plugin_attempt(world, call, retry, keep).await?;
    settle(world, call, &reply, retry, keep).await
}

/// One dispatch of a plugin step and the reading of its reply.
async fn plugin_attempt(
    world: &mut World,
    call: &PluginCall<'_>,
    retry: &Retry<'_>,
    keep: bool,
) -> Result<Reply, StepError> {
    let Target {
        lib, step_index, ..
    } = call.target;
    let attempt = retry.attempts + 1;
    world
        .trace
        .dispatching(retry.polling.as_ref().map(|p| (attempt, p.mode)));
    let dispatch_dir = world.artifacts.next_dir();
    let request = serde_json::to_string(&DispatchRequest {
        instance: &call.instance,
        args: &call.args.caps,
        docstring: call.args.docstring.as_ref(),
        table: call.args.table.as_ref(),
        artifacts_dir: dispatch_dir.display().to_string(),
        workspace_dir: call.workspace_dir.clone(),
        debug: world.debug,
        options: OptionsJson::from(&retry.effective),
        evidence: world.trace.evidence_on(),
        context_evidence: world.trace.evidence_on(),
        vars: if call.wants_vars {
            crate::plugin::request_vars(&world.vars, &world.redactor)
        } else {
            BTreeMap::default()
        },
        attempt,
        source_dir: call.source_dir.clone(),
    })
    .map_err(|error| StepError::plugin(format!("failed to encode the plugin request: {error}")))?;

    // The FFI call is synchronous and may block for seconds;
    // spawn_blocking keeps it off the executor. Passing the
    // host's tokio Handle across the boundary instead would
    // pin plugin and host to one tokio version.
    let plugins_for_call = Arc::clone(&call.plugins);
    let (call_group, call_instance) = (call.group.clone(), call.instance.clone());
    // The handle this file already holds, if any. Passing it in
    // keeps the dispatch to one blocking hop: resolving it out
    // here and then dispatching would cost two on the first
    // plugin step of every file.
    // Filtered by library, not just group: a handle is unique
    // within one plugin, never across two. `Plugins::load`
    // refuses two plugins claiming one group, so this cannot
    // differ today — the filter keeps it true locally.
    let cached = world
        .plugins
        .handle_for(&call.group, &call.instance)
        .filter(|(l, _)| *l == lib)
        .map(|(_, h)| h);
    let (handle, mut result) = tokio::task::spawn_blocking(move || {
        plugins_for_call.call_step(
            &call_group,
            &call_instance,
            lib,
            step_index,
            &request,
            cached,
        )
    })
    .await
    .map_err(|error| StepError::plugin(format!("the plugin dispatch task failed: {error}")))?
    .map_err(StepError::plugin)?;
    world
        .plugins
        .record(&call.group, &call.instance, lib, handle, call.per_worker);
    // Everything this reply reveals is registered before anything
    // else is read from it, on any status and in a fixed order
    // (`plugin::reply::absorb`): the error, a diagnostic or a
    // `not_yet` message may quote it.
    let blamed = Some((lib, handle));
    let shown = crate::plugin::reply::absorb(&result, &world.redactor, &call.instance)
        .map_err(|why| StepError::plugin(why).with_handle(blamed))?;
    // Read before anything is written, so a reply whose `output` is
    // refused changes nothing and its diagnostics still show.
    let output = crate::plugin::reply::outputs(&result).map_err(|why| {
        StepError::plugin(why)
            .with_diagnostics(crate::plugin::reply::dumps(&shown, &world.redactor))
            .with_handle(blamed)
    })?;
    if matches!(result.status, Status::Passed) {
        // Variables are published only on success: an
        // intermediate observation must not leak into the
        // scenario, a held pass that may still be followed
        // by a miss included.
        if keep {
            crate::plugin::reply::register_vars(&world.redactor, &result);
        } else {
            crate::plugin::reply::publish_vars(world, &mut result);
        }
    }
    // Printed once per reply, after everything it revealed is
    // registered, its variables included: a passing reply may
    // quote a value it just stored under a sensitive name. A
    // polled step prints once per attempt.
    crate::plugin::reply::print_output(&output, &world.redactor);
    let class = if matches!(result.status, Status::Passed) {
        None
    } else {
        let (class, note) = crate::plugin::reply::class(&result, &call.plugins);
        world.warnings.extend(note);
        class
    };
    // Whatever the status: the console shows diagnostics only of
    // a failure, the stream of every reply.
    for diagnostic in &shown {
        let notes = diagnostic.emit(&world.trace, &call.group, &call.instance, &dispatch_dir);
        world.warnings.extend(notes);
    }
    Ok(Reply {
        result,
        shown,
        blamed,
        class,
    })
}

/// What a reply means for the step: `Ok(true)` it passed, `Err` it failed and
/// `Ok(false)` the polling waited for another attempt: after `not_yet` under
/// `within`, after a pass that does not end the period under `hold`.
async fn settle(
    world: &mut World,
    call: &PluginCall<'_>,
    reply: &Reply,
    retry: &mut Retry<'_>,
    keep: bool,
) -> Result<bool, StepError> {
    let class = reply.class;
    let message = reply.result.message();
    match reply.result.status {
        Status::Passed => match &retry.polling {
            Some(polling) if keep => {
                retry.attempts += 1;
                polling.pause().await;
                Ok(false)
            }
            _ => Ok(true),
        },
        Status::Fatal => Err(reply.failure(
            world,
            StepError::new(class.unwrap_or(FailureKind::Plugin), message),
        )),
        Status::NotYet if !call.target.assertion => Err(reply.failure(
            world,
            StepError::new(
                class.unwrap_or(FailureKind::Plugin),
                format!(
                    "a plugin action answered not_yet, which only an assertion may do: {message}"
                ),
            ),
        )),
        Status::NotYet => {
            let error = reply.failure(
                world,
                StepError::new(class.unwrap_or(FailureKind::Assertion), message),
            );
            // Without an armed `within` there is no second
            // attempt, so not_yet is simply a failure.
            if !matches!(&retry.polling, Some(p) if p.mode == PollMode::Within) {
                return Err(error);
            }
            // `options_instance` is read from the first `not_yet` only.
            if retry.attempts == 0
                && let Some(name) = &reply.result.options_instance
            {
                // Before the first wait, so it already sleeps
                // this instance's interval.
                let base = call
                    .plugins
                    .options_for(&call.group, name)
                    .map_err(|e| reply.failure(world, StepError::plugin(e)))?;
                retry.effective = match &retry.layer {
                    Some(layer) => base.apply(layer),
                    None => Ok(base.clone()),
                }
                .map_err(|e| reply.failure(world, StepError::plugin(e)))?;
                if let Some(polling) = &mut retry.polling {
                    polling.retarget(&retry.effective.polling);
                }
            }
            retry.attempts += 1;
            world.trace.attempt(retry.attempts, &error.message);
            if let Some(polling) = &mut retry.polling {
                polling.after_not_yet(&error).await?;
            }
            Ok(false)
        }
    }
}
