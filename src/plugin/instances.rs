//! The life of a plugin instance: created on first use, reset at a scenario
//! boundary, dropped when its file or the run ends.

use super::abi::{DispatchResult, GroupInitRequest, GroupInstance, InitRequest, OptionsJson};
use super::{Plugins, undeclared};
use crate::config::InstanceSpec;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// (lib index, handle): a handle is unique within one plugin but not across
/// plugins, so the key must carry the library index.
type Key = (usize, u64);

/// Every live instance, shared and per-file alike, and the plugin calls that
/// are creating or dropping one right now. `Plugins::shutdown` can run while
/// files are still running (an interrupt), so the two are kept under one lock:
/// at any moment an instance is registered, or a call counted in `in_flight`
/// answers for it.
#[derive(Debug, Default)]
pub(super) struct Instances {
    state: Mutex<State>,
    /// Signalled when `in_flight` reaches zero.
    idle: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// key -> (group, instance), the names a message uses.
    live: BTreeMap<Key, (String, String)>,
    /// Set once, by `shutdown`: nothing is created or registered afterwards.
    closed: bool,
    /// Inits and drops whose plugin call has not finished.
    in_flight: usize,
}

/// One counted plugin call. The count comes down on drop, so an early return
/// or a panic cannot leave `shutdown` waiting for a call that is over.
#[derive(Debug)]
struct InFlight<'a>(&'a Instances);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.in_flight -= 1;
        if state.in_flight == 0 {
            self.0.idle.notify_all();
        }
    }
}

impl Instances {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts an init that is about to start; `None` once closed.
    fn begin_init(&self) -> Option<InFlight<'_>> {
        let mut state = self.lock();
        if state.closed {
            return None;
        }
        state.in_flight += 1;
        Some(InFlight(self))
    }

    /// Records a live instance; `false` if the registry closed while its init
    /// ran, and then the caller has to drop it.
    #[must_use]
    fn register(&self, key: Key, name: (String, String)) -> bool {
        let mut state = self.lock();
        if state.closed {
            return false;
        }
        state.live.insert(key, name);
        true
    }

    /// Removes an instance that is about to be dropped and counts that drop.
    fn begin_drop(&self, key: Key) -> Option<((String, String), InFlight<'_>)> {
        let mut state = self.lock();
        let name = state.live.remove(&key)?;
        state.in_flight += 1;
        Some((name, InFlight(self)))
    }

    /// The (group, instance) of a live handle.
    pub(super) fn name(&self, key: Key) -> Option<(String, String)> {
        self.lock().live.get(&key).cloned()
    }

    /// Refuses every later instance and returns the live ones.
    fn close(&self) -> Vec<Key> {
        let mut state = self.lock();
        state.closed = true;
        state.live.keys().copied().collect()
    }

    /// Blocks until no init and no drop is running.
    fn wait_idle(&self) {
        drop(
            self.idle
                .wait_while(self.lock(), |state| state.in_flight > 0)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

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
        let refused = || {
            format!(
                "resources.{group}.{instance}: the run was interrupted, no new instance is created"
            )
        };
        // Held to the end of this function: `shutdown` must not see the count
        // at zero between the init and the instance's registration or drop.
        let _in_flight = self.registry.begin_init().ok_or_else(refused)?;
        let created = self.libs[lib]
            .init_instance(&request)
            .map_err(|error| format!("{error:#}"))?
            .map_err(|failure| match (scoped, failure.instance) {
                (_, Some(named)) => format!("resources.{group}.{named}: {}", failure.error),
                (true, None) => format!("resources.{group}: {}", failure.error),
                (false, None) => format!("resources.{group}.{instance}: {}", failure.error),
            })?;
        let name = self.handle_key(group, instance);
        if !self.registry.register((lib, created), name.clone()) {
            // Closed while the init ran. Nothing else knows this handle.
            self.drop_handle((lib, created), &name);
            return Err(refused());
        }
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
            let shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(handle) = shared.get(&key) {
                return Ok(*handle);
            }
        }
        let created = self.create_instance(group, instance, lib)?;

        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        // Another worker got there first: drop the loser's own instance, off
        // the lock, and answer with the winner's handle either way.
        if let Some(winner) = shared.get(&key).copied() {
            drop(shared);
            self.drop_instances(&[(lib, created)]);
            return Ok(winner);
        }
        // A `shutdown` since the registration has already dropped `created`.
        // Caching it leaks nothing: the plugin refuses the dead handle.
        shared.insert(key, created);
        Ok(created)
    }

    /// Drops instances a file owned. Unknown handles are ignored: `run_file`
    /// calls this on every exit path and must not care whether something else
    /// already swept them.
    pub fn drop_instances(&self, handles: &[(usize, u64)]) {
        for key in handles {
            // `_in_flight` lives until the plugin has answered and any warning
            // is printed: the handle is out of the registry by now, so the
            // count is all that tells `shutdown` about it.
            let Some((name, _in_flight)) = self.registry.begin_drop(*key) else {
                continue;
            };
            self.drop_handle(*key, &name);
        }
    }

    /// The plugin call of a drop. A cleanup failure is a warning, never a
    /// scenario failure: the file's result is already decided, and turning a
    /// failed drop into a test failure would misreport the system under test.
    fn drop_handle(&self, (lib, handle): Key, (group, instance): &(String, String)) {
        let error = match self.libs[lib].drop_instance(handle) {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(error) => format!("{error:#}"),
        };
        eprintln!(
            "{}",
            crate::privacy::mask_text(&format!(
                "warning: dropping {} failed: {error}",
                label(group, instance)
            ))
        );
    }

    #[cfg(test)]
    pub(crate) fn registered_count(&self) -> usize {
        self.registry.lock().live.len()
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
            let Some((group, instance)) = self.registry.name((*lib, *handle)) else {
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
    /// Called after the worker pool has drained, and by the interrupt handler
    /// while files are still running. So it first closes the registry, which
    /// fails every later step that needs a new instance, and at the end waits
    /// for the inits and drops that were already in flight: an init that ends
    /// now drops its own instance. No lock is held across a plugin call. An
    /// init or a drop that never returns keeps it waiting; a second signal
    /// ends the process regardless.
    pub fn shutdown(&self) {
        let live = self.registry.close();
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.drop_instances(&live);
        self.registry.wait_idle();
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
