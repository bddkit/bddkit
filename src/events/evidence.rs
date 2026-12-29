//! The evidence emitters of a step in flight.

use super::{
    Artifacts, HttpDiagnostic, INLINE_LIMIT, Mode, Path, Plain, SqlDiagnostic, Trace, Value, json,
    media_type, written,
};

impl Trace {
    /// Runs `emit` with the scenario's first failed step as the step in
    /// flight, for evidence read after its `step_finished`. `own`: the
    /// evidence comes from the handle that step dispatched to, so it carries
    /// the number of the last dispatch.
    pub fn after_failure(&mut self, own: bool, emit: impl FnOnce(&Self)) {
        let Some((step, mode, dispatch)) = self.failed.filter(|(_, mode, _)| *mode != Mode::Off)
        else {
            return;
        };
        self.open.push(step);
        self.modes.push(mode);
        self.dispatch = dispatch.filter(|_| own);
        emit(self);
        self.open.pop();
        self.modes.pop();
        self.dispatch = None;
    }

    /// Masked text as the stream carries it: itself when short, else a file
    /// reference. A file that cannot be written leaves the head of the text
    /// inline, marked, rather than a long body in the event.
    fn text(&self, masked: String, file_name: &str) -> Value {
        let Some(artifacts) = &self.evidence else {
            return masked.into();
        };
        if masked.len() <= INLINE_LIMIT {
            return masked.into();
        }
        // Held in memory under the cap, so a passing scenario leaves nothing
        // of it on disk; past the cap it is written at once.
        if self.mode() == Mode::Deferred {
            let mut held = self.held();
            if held.bytes + masked.len() <= self.cap {
                let path = artifacts.next_dir().join(file_name);
                let reference = json!({
                    "path": artifacts.relative(&path).unwrap_or_default(),
                    "size": masked.len(), "media_type": media_type(file_name),
                });
                held.bytes += masked.len();
                held.files.push((path, masked));
                return reference;
            }
        }
        written(artifacts, &masked, file_name)
    }

    /// What a `Show …` or `Print table:` step printed, as evidence of the step
    /// that printed it: group `debug`, kind `text`, no resource — the host has
    /// no instance. Outside the `--evidence` switch on purpose (spec 9.1): the
    /// tester asked to be shown this, so it is recorded whenever the run has a
    /// stream. The text is masked here, as the stderr line is.
    pub fn printed(&self, artifacts: &Artifacts, text: &str) {
        let (Some(events), Some(step)) = (self.events.as_ref(), self.open.last()) else {
            return;
        };
        let mut fields = json!({
            "file": self.file, "scenario": self.scenario, "step": step,
            "group": "debug", "kind": "text",
        });
        let masked = self.redactor.mask(text);
        let content = if masked.len() <= INLINE_LIMIT {
            masked.into()
        } else {
            written(artifacts, &masked, "printed.txt")
        };
        match (fields.as_object_mut(), content) {
            (Some(into), Value::Object(reference)) => into.extend(reference),
            (_, inline) => fields["content"] = inline,
        }
        events.emit("evidence", fields);
    }

    fn evidence_event(
        &self,
        group: &str,
        resource: &str,
        kind: &str,
        title: Option<&str>,
        payload: Value,
    ) {
        let Some(step) = self.open.last() else {
            return;
        };
        let mut fields = json!({
            "file": self.file, "scenario": self.scenario, "step": step,
            "group": group, "resource": resource, "kind": kind,
        });
        if let Some((attempt, _)) = self.dispatch {
            fields["attempt"] = attempt.into();
        }
        if let Some(title) = title {
            fields["title"] = self.redactor.mask(title).into();
        }
        if let (Some(into), Value::Object(from)) = (fields.as_object_mut(), payload) {
            into.extend(from);
        }
        self.record("evidence", fields);
    }

    /// An `http` diagnostic of a plugin's group, with the title it may give.
    pub fn http_in(&self, group: &str, diagnostic: &HttpDiagnostic, title: Option<&str>) {
        if !self.evidence_on() {
            return;
        }
        let place = |text: String, name: &str| self.text(text, name);
        let content = diagnostic.content(&self.redactor, &place);
        self.evidence_event(
            group,
            &diagnostic.resource,
            "http",
            title,
            json!({ "content": content }),
        );
    }

    /// An `sql` diagnostic of a plugin's group, with the title it may give.
    pub fn sql_in(&self, group: &str, diagnostic: &SqlDiagnostic, title: Option<&str>) {
        if !self.evidence_on() {
            return;
        }
        self.evidence_event(
            group,
            &diagnostic.resource,
            "sql",
            title,
            json!({ "content": diagnostic.content(&self.redactor) }),
        );
    }

    /// A plugin's diagnostic, whatever the status of its reply. `path` is
    /// absolute or relative to the dispatch's `artifacts_dir`; a file outside
    /// the root is copied in first. Returns what could not be done, as warnings.
    pub fn diagnostic(
        &self,
        group: &str,
        instance: &str,
        dispatch_dir: &Path,
        diagnostic: &Plain,
    ) -> Vec<String> {
        let Some(artifacts) = self.evidence.as_ref().filter(|_| self.evidence_on()) else {
            return Vec::new();
        };
        let mut warnings = Vec::new();
        let mut payload = json!({});
        if let Some(content) = &diagnostic.content {
            let masked = if diagnostic.kind == "json" {
                self.redactor.register(&self.redactor.json_hits(content));
                self.redactor.mask_json(content)
            } else {
                self.redactor.mask(content)
            };
            let name = if diagnostic.kind == "json" {
                "content.json"
            } else {
                "content.txt"
            };
            match self.text(masked, name) {
                // Beside a `path` the reference is nested, so the file the
                // plugin reported cannot overwrite its keys.
                Value::Object(reference) if diagnostic.path.is_some() => {
                    payload["content"] = Value::Object(reference);
                }
                Value::Object(reference) => {
                    if let Some(object) = payload.as_object_mut() {
                        object.extend(reference);
                    }
                }
                inline => payload["content"] = inline,
            }
        }
        if let Some(reported) = &diagnostic.path {
            match artifacts.reference(&dispatch_dir.join(reported)) {
                Ok((path, size)) => {
                    payload["media_type"] = match diagnostic.media_type.as_deref() {
                        Some(declared) if !declared.is_empty() => declared.into(),
                        _ => media_type(&path).into(),
                    };
                    payload["path"] = path.into();
                    payload["size"] = size.into();
                }
                Err(error) => warnings.push(format!(
                    "evidence file {reported:?} of {:?} could not be referenced: {error}",
                    diagnostic.title
                )),
            }
        }
        self.evidence_event(
            group,
            instance,
            &diagnostic.kind,
            Some(&diagnostic.title),
            payload,
        );
        warnings
    }

    /// A `not_yet` of an eventual assertion, or the miss of a held one.
    pub fn attempt(&self, n: u64, message: &str) {
        let Some(step) = self.open.last() else {
            return;
        };
        self.record(
            "attempt",
            json!({
                "file": self.file, "scenario": self.scenario, "step": step,
                "n": n, "message": self.redactor.mask(message),
            }),
        );
    }
}
