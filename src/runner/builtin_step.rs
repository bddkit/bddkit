//! A built-in step: one dispatch, or several under an armed eventual-assertion
//! modifier.

use super::{Args, OptionsSource, PollMode, Polling, StepId, StepKind, dispatch};
use crate::failure::StepError;
use crate::feature::ExpandedStep;
use crate::polling::AttemptError;
use crate::steps::Registry;
use crate::world::World;

/// A built-in step. An assertion with an armed modifier is retried until it
/// passes (`within`) or until it misses (`hold`), or the period ends.
pub(super) async fn run(
    world: &mut World,
    reg: &Registry,
    step: &ExpandedStep,
    id: StepId,
    kind: StepKind,
    args: &Args,
) -> Result<(), StepError> {
    match kind {
        StepKind::Action => dispatch(world, id, args)
            .await
            .map_err(AttemptError::into_error),
        StepKind::Assertion {
            source: source_kind,
            ..
        } => {
            let Some((mode, layer)) = world.take_options() else {
                return dispatch(world, id, args)
                    .await
                    .map_err(AttemptError::into_error);
            };
            let base = match source_kind {
                OptionsSource::Global => world.options.clone(),
            };
            let effective = base.apply(&layer).map_err(StepError::input)?;
            let shown = reg.display_text(&step.text, &world.redactor);
            let mut polling = Polling::new(&shown, &effective.polling, mode);
            let mut attempt = 0;
            loop {
                attempt += 1;
                let checked = tokio::time::Instant::now();
                // Asked before the check, see `Polling::is_last`.
                let keep = mode == PollMode::Hold && !polling.is_last();
                world.trace.dispatching(Some((attempt, mode)));
                match (dispatch(world, id, args).await, mode) {
                    (Ok(()), _) if keep => polling.pause().await,
                    (Ok(()), _) => return Ok(()),
                    (Err(miss), PollMode::Hold) => {
                        let error = miss.into_error();
                        world.trace.attempt(attempt, &error.message);
                        return Err(polling.broken(checked, attempt, error));
                    }
                    (Err(AttemptError::Fatal(error)), PollMode::Within) => return Err(error),
                    (Err(AttemptError::NotYet(error)), PollMode::Within) => {
                        world.trace.attempt(attempt, &error.message);
                        polling.after_not_yet(&error).await?;
                    }
                }
            }
        }
    }
}
