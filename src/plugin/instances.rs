//! The life of a plugin instance: created on first use, reset at a scenario
//! boundary, dropped when its file or the run ends.

use super::abi::{DispatchResult, GroupInitRequest, GroupInstance, InitRequest, OptionsJson};
use super::{Plugins, undeclared};
use crate::config::InstanceSpec;
use anyhow::{Context, Result};

impl Plugins {
    /// The one blocking entry point. Everything FFI happens here, so the caller
    /// wraps exactly this in `spawn_blocking`.
    ///
    /// `existing` is the handle the caller already holds for this instance, if
    /// any. Passing it keeps a dispatch to ONE blocking hop: resolving the
    /// handle in the async context and then dispatching would cost two on the
    /// first plugin step of every file. The handle comes back so the caller can
    /// record it.
    pub fn call_step(
        &self,
        group: &str,
        instance: &str,
        lib: usize,
        step: usize,
        request: &str,
        existing: Option<u64>,
    ) -> Result<(u64, DispatchResult), String> {
        // Computed BEFORE the handle is resolved: afterwards `existing.is_none()`
        // no longer says whether THIS call is the one that created the instance.
        let created = existing.is_none() && self.is_per_worker(lib);
        let handle = match existing {
            Some(handle) => handle,
            None if self.is_per_worker(lib) => self.create_instance(group, instance, lib)?,
            None => self.shared_handle(group, instance, lib)?,
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a step index is below the manifest's step count, far under u32::MAX"
        )]
        let step = step as u32;
        match self.libs[lib].dispatch(handle, step, request) {
            Ok(result) => Ok((handle, result)),
            Err(error) => {
                // A handle the caller never received is a handle nothing drops
                // until shutdown — and the next step in this file, finding no
                // cached handle, would create a second one. A `shared` handle
                // is already in `shared` by now, so it survives the failure and
                // is reused; only a per-file one is this call's to undo.
                if created {
                    self.drop_instances(&[(lib, handle)]);
                }
                Err(format!("{error:#}"))
            }
        }
    }

    /// Creates an instance unconditionally. Used for `per_worker`, where every
    /// file gets its own and there is nothing to look up.
    fn create_instance(&self, group: &str, instance: &str, lib: usize) -> Result<u64, String> {
        let key = (group.to_string(), instance.to_string());
        let spec = self
            .declared
            .get(&key)
            .ok_or_else(|| undeclared(group, instance))?;
        let scoped = self.is_group_scoped(lib);
        let request = if scoped {
            self.group_init_request(group)
        } else {
            self.init_request(spec)
        }
        .map_err(|error| format!("{error:#}"))?;
        let created = self.libs[lib]
            .init_instance(&request)
            .map_err(|error| format!("{error:#}"))?
            .map_err(|failure| match (scoped, failure.instance) {
                (_, Some(named)) => format!("resources.{group}.{named}: {}", failure.error),
                (true, None) => format!("resources.{group}: {}", failure.error),
                (false, None) => format!("resources.{group}.{instance}: {}", failure.error),
            })?;
        let (group, instance) = self.handle_key(group, instance);
        self.register(lib, created, &group, &instance);
        Ok(created)
    }

    /// Lazily creates the one instance a `shared` plugin has for the whole run.
    /// The `Mutex` is never held across `init_instance`: two workers may both
    /// build one, and the loser drops its own rather than serialising every
    /// worker behind a lock held across a network round trip.
    pub(super) fn shared_handle(
        &self,
        group: &str,
        instance: &str,
        lib: usize,
    ) -> Result<u64, String> {
        let key = self.handle_key(group, instance);
        {
            let shared = self
                .shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(handle) = shared.get(&key) {
                return Ok(*handle);
            }
        }
        let created = self.create_instance(group, instance, lib)?;

        let mut shared = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Another worker got there first: drop the loser's own instance, off
        // the lock, and answer with the winner's handle either way.
        if let Some(winner) = shared.get(&key).copied() {
            drop(shared);
            self.drop_instances(&[(lib, created)]);
            return Ok(winner);
        }
        shared.insert(key, created);
        Ok(created)
    }

    /// Records a live instance. Called on every successful `init_instance`,
    /// whatever its ownership.
    fn register(&self, lib: usize, handle: u64, group: &str, instance: &str) {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert((lib, handle), (group.to_string(), instance.to_string()));
    }

    /// Drops instances a file owned. Unknown handles are ignored: `run_file`
    /// calls this on every exit path and must not care whether something else
    /// already swept them.
    pub fn drop_instances(&self, handles: &[(usize, u64)]) {
        for (lib, handle) in handles {
            let named = self
                .registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&(*lib, *handle));
            let Some((group, instance)) = named else {
                continue;
            };
            // A cleanup failure is a warning, never a scenario failure: the
            // file's result is already decided, and turning a failed drop into
            // a test failure would misreport the system under test.
            match self.libs[*lib].drop_instance(*handle) {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    eprintln!(
                        "{}",
                        crate::privacy::mask_text(&format!(
                            "warning: dropping {} failed: {error}",
                            label(&group, &instance)
                        ))
                    );
                }
                Err(error) => {
                    eprintln!(
                        "{}",
                        crate::privacy::mask_text(&format!(
                            "warning: dropping {} failed: {error:#}",
                            label(&group, &instance)
                        ))
                    );
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn registered_count(&self) -> usize {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Resets exactly the instances the caller names, and nothing else.
    ///
    /// This is what stops the reset being a broadcast. It used to walk every
    /// live instance, so one worker's scenario boundary cleared state another
    /// worker was mid-scenario in, and a failed reset was attributed to
    /// whichever file reached a boundary first — including a file with no
    /// plugin steps at all. The caller now passes only what its own file
    /// touched, so neither can happen.
    ///
    /// The first failure wins and every remaining instance is still attempted:
    /// leaving some unreset because an earlier one refused would be worse.
    pub fn reset_instances(&self, handles: &[(usize, u64)]) -> Result<(), String> {
        let mut failure = None;
        for (lib, handle) in handles {
            let named = self
                .registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&(*lib, *handle))
                .cloned();
            let Some((group, instance)) = named else {
                continue;
            };
            let error = match self.libs[*lib].reset_scenario(*handle) {
                Ok(Ok(())) => continue,
                // The plugin answered, and answered that it failed.
                Ok(Err(error)) => error,
                // The call itself failed: a malformed reply, a NUL byte.
                Err(error) => format!("{error:#}"),
            };
            failure.get_or_insert(format!(
                "resetting {} failed: {error}",
                label(&group, &instance)
            ));
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Every instance that was created is dropped, including after a failed or
    /// `--fail-fast` run: a plugin's external process must not outlive the run.
    /// That includes handles a file owned but never dropped, because it
    /// panicked and lost its `World` — which is what makes a panicking file
    /// safe rather than a leak.
    ///
    /// Call it once, after every worker has finished. It takes `&self`, so the
    /// registry stays usable afterwards, but a `call_step` after this point
    /// creates an instance nothing will ever drop. The single call site — after
    /// the pool drains — is what prevents that; a flag would mean a check
    /// inside the lock region for a hazard that cannot arise.
    pub fn shutdown(&self) {
        // The keys are copied out, not taken: `drop_instances` removes each one
        // itself and needs the names still there to say what it failed to drop.
        // That makes the sweep a sequence of per-handle removals rather than one
        // atomic take — not observable, because the worker pool has drained by
        // the time this runs and nothing else touches the registry.
        let live: Vec<(usize, u64)> = {
            let registry = self
                .registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.keys().copied().collect()
        };
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.drop_instances(&live);
    }

    pub(super) fn init_request(&self, spec: &InstanceSpec) -> Result<String> {
        serde_json::to_string(&InitRequest {
            group: &spec.group,
            instance: &spec.name,
            config: &spec.config,
            options: OptionsJson::from(&spec.options),
            concurrency: self.concurrency,
        })
        .with_context(|| format!("failed to encode resources.{}.{}", spec.group, spec.name))
    }

    /// The one `init_instance` request of a group-scoped handle: every
    /// declared instance of the group, the implicit one included.
    fn group_init_request(&self, group: &str) -> Result<String> {
        let instances = self
            .declared
            .values()
            .filter(|spec| spec.group == group)
            .map(|spec| {
                (
                    spec.name.as_str(),
                    GroupInstance {
                        config: &spec.config,
                        options: OptionsJson::from(&spec.options),
                    },
                )
            })
            .collect();
        serde_json::to_string(&GroupInitRequest {
            group,
            instances,
            concurrency: self.concurrency,
        })
        .with_context(|| format!("failed to encode resources.{group}"))
    }
}

/// A handle's name in a message: `group` for a group-scoped one, whose key
/// carries no instance.
fn label(group: &str, instance: &str) -> String {
    if instance.is_empty() {
        group.to_string()
    } else {
        format!("{group}.{instance}")
    }
}

#[cfg(test)]
mod tests;
