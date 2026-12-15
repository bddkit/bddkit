//! The `media` event: a file or a link a plugin returned when a scenario or a
//! file ended.

use super::Trace;
use crate::artifacts::{Artifacts, media_type};
use crate::plugin::reply::Plain;
use serde_json::json;
use std::path::Path;

impl Trace {
    /// Written whenever the run has a stream, whatever `--evidence` names, and
    /// outside every step: a hook runs when no step is open. `scenario` says
    /// the event comes from `scenario_end`. Returns what could not be done, as
    /// warnings that name the file and the title, never a url; the caller
    /// masks them.
    pub fn media(
        &self,
        artifacts: &Artifacts,
        scenario: bool,
        (group, instance): (&str, &str),
        dir: &Path,
        media: &Plain,
    ) -> Vec<String> {
        let Some(events) = &self.events else {
            return Vec::new();
        };
        let mut fields = json!({
            "file": self.file,
            "group": group,
            "resource": media.resource.as_deref().unwrap_or(instance),
            "kind": media.kind,
            "title": self.redactor.mask(&media.title),
        });
        if scenario {
            fields["scenario"] = self.scenario.into();
        }
        let declared = media.media_type.as_deref().filter(|name| !name.is_empty());
        if let Some(url) = &media.url {
            fields["url"] = self.redactor.mask(url).into();
            let name = url.split(['?', '#']).next().unwrap_or(url);
            fields["media_type"] = declared.unwrap_or_else(|| media_type(name)).into();
        } else if let Some(reported) = &media.path {
            match artifacts.reference(&dir.join(reported)) {
                Ok((path, size)) => {
                    fields["media_type"] = declared.unwrap_or_else(|| media_type(&path)).into();
                    fields["path"] = path.into();
                    fields["size"] = size.into();
                }
                Err(error) => {
                    return vec![format!(
                        "media file {reported:?} of {:?} could not be referenced: {error}",
                        media.title
                    )];
                }
            }
        }
        // The run's own clock: wall time is reported once, by `run_started`.
        let started = media
            .started_at_unix_ms
            .and_then(|at| u64::try_from(at).ok())
            .and_then(|at| at.checked_sub(events.started_unix_ms()));
        if let Some(started) = started {
            fields["started_t"] = started.into();
        }
        events.emit("media", fields);
        Vec::new()
    }
}
