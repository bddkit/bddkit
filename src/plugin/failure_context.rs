//! `bddkit_failure_context`: asking the plugins and reading what they answer.

use super::Plugins;
use super::abi::{Diagnostic, DispatchResult};
use super::reply::{self, Shown, absorb};
use crate::privacy::Redactor;
use serde::Deserialize;

/// One handle's `bddkit_failure_context` call.
pub struct ContextCall {
    pub handle: (usize, u64),
    pub group: String,
    pub instance: String,
    pub plugin: String,
    pub reply: Result<String, String>,
}

/// A diagnostic a failure context marked `evidence`.
pub struct ContextEvidence {
    pub handle: (usize, u64),
    pub group: String,
    pub instance: String,
    pub shown: Shown,
}

impl Plugins {
    /// What each named handle's plugin adds to a failure, in the order given:
    /// who it is and its raw reply, or why there is none. A plugin that
    /// exports no `bddkit_failure_context` is skipped without a word, and so
    /// is a handle that is no longer registered. The reply is parsed by the
    /// caller (`context_dumps`), which holds the redactor.
    pub fn failure_contexts(&self, handles: &[(usize, u64)]) -> Vec<ContextCall> {
        handles
            .iter()
            .filter_map(|&handle| {
                let library = &self.libs[handle.0];
                let (group, instance) = self.registry.name(handle)?;
                let reply = library.failure_context(handle.1)?;
                Some(ContextCall {
                    handle,
                    group,
                    instance,
                    plugin: library.name.clone(),
                    // The anyhow text names the call and the plugin and holds
                    // no reply, but the line is stable and quotes nothing.
                    reply: reply.map_err(|_| "it returned nothing".to_string()),
                })
            })
            .collect()
    }
}

/// The reply of `bddkit_failure_context`: the dispatch reply's diagnostics,
/// `secrets` and `scan`, and the envelope's `ok`/`error` a plugin's panic guard
/// answers with.
#[derive(Deserialize)]
struct ContextReply {
    #[serde(default)]
    ok: Option<bool>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    secrets: Vec<String>,
    #[serde(default)]
    scan: Vec<crate::diagnostic::ScanItem>,
}

/// The dump texts the plugins' failure contexts add, in order. What a reply
/// reveals is registered like a dispatch reply's. Returned beside them are the
/// diagnostics marked `evidence`, for the caller to emit once every reply is
/// registered. A reply that is NULL, malformed,
/// an error or of a shape that does not fit becomes one line and never
/// changes the failure; the line quotes none of the reply except an error the
/// plugin states in its own envelope, which the caller masks.
pub fn context_dumps(
    calls: Vec<ContextCall>,
    redactor: &Redactor,
) -> (Vec<String>, Vec<ContextEvidence>) {
    let mut dumps = Vec::new();
    let mut evidence = Vec::new();
    for ContextCall {
        handle,
        group,
        instance,
        plugin: name,
        reply,
    } in calls
    {
        let unavailable =
            |why: &str| format!("failure context of plugin {name:?} unavailable: {why}");
        let text = match reply {
            Ok(text) => text,
            Err(why) => {
                dumps.push(unavailable(&why));
                continue;
            }
        };
        let Ok(parsed) = serde_json::from_str::<ContextReply>(&text) else {
            // Its secrets still count, though nothing else of it is shown.
            if let Some(salvaged) = DispatchResult::salvage(&text, String::new()) {
                let _ = absorb(&salvaged, redactor, &instance);
            }
            dumps.push(unavailable("the reply is malformed"));
            continue;
        };
        // Registered first, error or not: the plugin's own `error` is shown
        // below and may quote what the same reply declares secret.
        let result = DispatchResult {
            status: super::abi::Status::Passed,
            vars: std::collections::BTreeMap::default(),
            diagnostics: parsed.diagnostics,
            secrets: parsed.secrets,
            scan: parsed.scan,
            error: None,
            class: None,
            options_instance: None,
            output: Vec::new(),
            global_vars: std::collections::BTreeMap::default(),
        };
        let absorbed = absorb(&result, redactor, &instance);
        if parsed.ok == Some(false) || parsed.error.is_some() {
            let why = parsed
                .error
                .as_deref()
                .unwrap_or("the plugin reported a failure");
            dumps.push(unavailable(why));
            continue;
        }
        match absorbed {
            Ok(shown) => {
                dumps.extend(reply::dumps(&shown, redactor));
                // One `Shown` per diagnostic, in order, when none is refused.
                for (diagnostic, shown) in result.diagnostics.iter().zip(shown) {
                    if diagnostic.evidence != Some(true.into()) {
                        continue;
                    }
                    evidence.push(ContextEvidence {
                        handle,
                        group: group.clone(),
                        instance: instance.clone(),
                        shown,
                    });
                }
            }
            Err(why) => dumps.push(unavailable(&why)),
        }
    }
    (dumps, evidence)
}
