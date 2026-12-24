//! `bddkit run --events <path>`: one JSON object per line while the run happens.
//!
//! Emit sites build a `serde_json::Map` and send it into an unbounded channel;
//! ONE thread owns the file, assigns `seq`, tallies the totals, serialises and
//! writes. A send never waits and never fails loudly (the receiver is gone
//! after the terminator, and a file still in flight must not panic over it),
//! so a slow reader of a FIFO cannot change a test's timing.

use crate::artifacts::{Artifacts, media_type};
use crate::diagnostic::{HttpDiagnostic, SqlDiagnostic};
use crate::failure::FailureKind;
use crate::feature::{ExpandedScenario, LoadedFeature, ScenarioRef, display_path};
use crate::plugin::reply::Plain;
use crate::polling::PollMode;
use crate::privacy::Redactor;
use crate::steps::StepKind;
use crate::vars::NULL_SENTINEL;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod definition;
pub use definition::{Definition, Matched};
mod media;
mod skipped;
mod sources;
pub use sources::{EVIDENCE_BUFFER, Sources, buffer_from_env, sources_from_env};

/// Opened exactly once, for the whole run, and never through `report::prepare`:
/// that one closes the file again, and a FIFO's reader would see end-of-file
/// before the first event. On a regular file the open truncates, so a run that
/// is refused leaves an empty stream.
pub fn open(path: &Path) -> Result<File> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(path)
        })
        .with_context(|| format!("cannot open the events file {}", path.display()))
}

type Writer = Arc<Mutex<Option<JoinHandle<io::Result<()>>>>>;

#[derive(Clone)]
pub struct Events {
    tx: Sender<Value>,
    start: Instant,
    /// The wall clock at `start`: the one reading `run_started` reports, so a
    /// time a plugin sends converts onto the scale of `t`.
    started_unix_ms: u64,
    writer: Writer,
}

impl Events {
    #[expect(
        clippy::expect_used,
        reason = "the OS refused a thread before any file ran"
    )]
    pub fn start(out: impl Write + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let writer = std::thread::Builder::new()
            .name("bddkit-events".into())
            .spawn(move || write_loop(out, &rx))
            .expect("spawn the events writer");
        Self {
            tx,
            start: Instant::now(),
            started_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(0)),
            writer: Arc::new(Mutex::new(Some(writer))),
        }
    }

    pub fn started_unix_ms(&self) -> u64 {
        self.started_unix_ms
    }

    fn millis(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// `fields` is a JSON object, as every caller's `json!({..})` is; `type`
    /// and `t` are added here, at the emit site, and `seq` by the writer.
    fn envelope(&self, kind: &str, mut fields: Value) -> Value {
        fields["type"] = kind.into();
        fields["t"] = self.millis().into();
        fields
    }

    pub fn emit(&self, kind: &str, fields: Value) {
        let _ = self.tx.send(self.envelope(kind, fields));
    }

    /// Writes `run_finished` and waits until it is on disk. The first caller
    /// wins: the writer closes after the first terminator, so a second call
    /// (the interrupt handler and `run` can both get here) neither adds a line
    /// nor returns before the first has been flushed. Blocking — call it from
    /// `spawn_blocking`. The error is the first write that failed.
    pub fn finish(&self, fields: Value) -> io::Result<()> {
        let _ = self.tx.send(self.envelope(TERMINATOR, fields));
        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match writer.take() {
            Some(handle) => handle
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("the events writer panicked"))),
            None => Ok(()),
        }
    }
}

/// Bytes encoded before the writer stops draining to write and flush.
const BATCH_LIMIT: usize = 64 * 1024;

/// The last line. Whatever arrives after it is dropped.
const TERMINATOR: &str = "run_finished";

fn write_loop(mut out: impl Write, rx: &Receiver<Value>) -> io::Result<()> {
    let mut tally = Tally::new();
    let mut failed = None;
    let mut batch = Vec::new();
    while let Ok(first) = rx.recv() {
        let mut next = Some(first);
        let mut closing = false;
        while let Some(event) = next {
            closing = tally.encode(event, &mut batch);
            // Capped: under load the queue never runs dry, and a batch that
            // waited for that would put nothing on disk until the run is over.
            if closing || batch.len() >= BATCH_LIMIT {
                break;
            }
            next = rx.try_recv().ok();
        }
        // Once a write has failed the writer keeps draining and writes nothing:
        // the run is not aborted, `run` reports the error after it.
        if failed.is_none()
            && let Err(error) = out.write_all(&batch).and_then(|()| out.flush())
        {
            failed = Some(error);
        }
        batch.clear();
        if closing {
            break;
        }
    }
    failed.map_or(Ok(()), Err)
}

struct Tally {
    seq: u64,
    t: u64,
    files: u64,
    scenarios: u64,
    failed: u64,
    skipped: u64,
    /// `NULL_SENTINEL` as `serde_json` writes it: a NUL is always `\u0000`.
    null_escaped: String,
}

impl Tally {
    fn new() -> Self {
        Self {
            seq: 0,
            t: 0,
            files: 0,
            scenarios: 0,
            failed: 0,
            skipped: 0,
            null_escaped: NULL_SENTINEL.replace('\0', "\\u0000"),
        }
    }

    /// Appends one line; true when it is the terminator.
    fn encode(&mut self, mut event: Value, batch: &mut Vec<u8>) -> bool {
        // Taken at the emit site on whichever thread; clamped here so `t`
        // never goes backwards in `seq` order.
        self.t = event["t"].as_u64().unwrap_or(0).max(self.t);
        event["t"] = self.t.into();
        event["seq"] = self.seq.into();
        self.seq += 1;
        let last = event["type"] == TERMINATOR;
        if event["type"] == "file_finished" {
            self.files += 1;
            self.scenarios += event["scenarios"].as_u64().unwrap_or(0);
            self.failed += event["failed"].as_u64().unwrap_or(0);
            self.skipped += event["skipped"].as_u64().unwrap_or(0);
        }
        // Counted from the lines written, on both ways out, so the totals of
        // an interrupted run are those of the files it had finished.
        if last {
            event["files"] = self.files.into();
            event["scenarios"] = self.scenarios.into();
            event["failed"] = self.failed.into();
            event["skipped"] = self.skipped.into();
            event["duration_ms"] = self.t.into();
        }
        // The SQL NULL sentinel is `<<null>>` in the stream, as
        // `runner::debug_display` already prints it. A literal backslash-u0000
        // in user text serialises as `\\u0000` and cannot match.
        let line = event.to_string();
        let line = if line.contains(&self.null_escaped) {
            line.replace(&self.null_escaped, "<<null>>")
        } else {
            line
        };
        batch.extend_from_slice(line.as_bytes());
        batch.push(b'\n');
        last
    }
}

pub(crate) fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// What happens to the evidence of the step in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    /// Written as it happens.
    Live,
    /// Held until the scenario ends; written only if it failed.
    Deferred,
}

/// A scenario's deferred evidence: events in the order they were produced,
/// and the long texts they reference, kept in memory until the scenario fails.
/// ponytail: only `files` counts against the cap; the events (each at most
/// `INLINE_LIMIT` of text) are not, so thousands of polling replays can exceed
/// it. Spill them to disk too if that ever bites.
#[derive(Default)]
struct Held {
    events: Vec<(&'static str, Value)>,
    files: Vec<(PathBuf, String)>,
    bytes: usize,
}

/// Where a step's text is written, when it is not where its caller is.
#[derive(Clone, Copy)]
pub struct Origin<'a> {
    pub line: usize,
    /// Position in a macro body, which carries no line of its own.
    pub index: Option<usize>,
    pub comment: Option<&'a str>,
}

/// The per-file half of the emitter: the file's name, the scenario ordinal, the
/// step counter and the stack of steps in flight. `World` owns one, so with no
/// `--events` every emit site is one branch on `None`.
pub struct Trace {
    events: Option<Events>,
    file: String,
    scenarios: usize,
    scenario: usize,
    steps: usize,
    open: Vec<usize>,
    /// The mode of each step in `open`, decided when it started.
    modes: Vec<Mode>,
    /// `--evidence`: where long text goes. `None` leaves every evidence method
    /// a no-op, as `events: None` does for the rest.
    evidence: Option<Arc<Artifacts>>,
    sources: Sources,
    /// Bytes of long text a scenario may hold in memory before it goes to disk.
    cap: usize,
    /// Scenario state: `I am collecting evidence`, and an `@evidence` tag.
    marked: bool,
    tagged: bool,
    held: Mutex<Held>,
    /// The number of the dispatch in flight, `None` for a step that is not
    /// polled. At `step_finished` it is how many attempts the step took.
    dispatch: Option<(u64, PollMode)>,
    /// Steps started in the scenario, and how many of them were live or deferred.
    started: usize,
    live: usize,
    deferred: usize,
    /// Masks every string BEFORE it becomes JSON, so a secret holding a quote
    /// or a backslash cannot slip past in its escaped form. Applies the file's
    /// set as it stands when each event is emitted; the stream is never rewritten.
    redactor: Redactor,
}

impl Trace {
    pub fn off() -> Self {
        Self {
            events: None,
            file: String::new(),
            scenarios: 0,
            scenario: 0,
            steps: 0,
            open: Vec::new(),
            modes: Vec::new(),
            evidence: None,
            sources: Sources::default(),
            cap: 0,
            marked: false,
            tagged: false,
            held: Mutex::default(),
            dispatch: None,
            started: 0,
            live: 0,
            deferred: 0,
            redactor: Redactor::disabled(),
        }
    }

    /// Turns on `vars`, `evidence` and `attempt` events from `sources`; a
    /// scenario holds at most `cap` bytes of long deferred text in memory.
    pub fn collect_evidence(&mut self, artifacts: Arc<Artifacts>, sources: Sources, cap: usize) {
        if self.events.is_some() && sources.any() {
            self.evidence = Some(artifacts);
            self.sources = sources;
            self.cap = cap;
        }
    }

    /// Whether the evidence of the step in flight may be kept, live or deferred.
    pub fn evidence_on(&self) -> bool {
        self.mode() != Mode::Off
    }

    fn mode(&self) -> Mode {
        self.modes.last().copied().unwrap_or(Mode::Off)
    }

    /// `I am collecting evidence` / `I am not collecting evidence`: decides
    /// the mode of the steps that start after it, until the scenario ends.
    pub fn mark(&mut self, on: bool) {
        self.marked = on;
    }

    /// Before every dispatch of a plugin step or of a polled built-in; `Some`
    /// for a polled step. It numbers the evidence written meanwhile.
    pub fn dispatching(&mut self, attempt: Option<(u64, PollMode)>) {
        self.dispatch = attempt;
    }

    fn decide(&self) -> Mode {
        let Sources {
            marked,
            failures,
            all,
        } = self.sources;
        if self.evidence.is_none() {
            Mode::Off
        } else if all || (marked && (self.marked || self.tagged)) {
            Mode::Live
        } else if failures {
            Mode::Deferred
        } else {
            Mode::Off
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// An evidence event of the step in flight: written, held or dropped.
    fn record(&self, kind: &'static str, mut fields: Value) {
        let Some(events) = &self.events else { return };
        match self.mode() {
            Mode::Live => events.emit(kind, fields),
            Mode::Deferred => {
                fields["deferred"] = true.into();
                self.held().events.push((kind, fields));
            }
            Mode::Off => {}
        }
    }

    pub fn set_redactor(&mut self, redactor: Redactor) {
        self.redactor = redactor;
    }

    /// Emits `file_started`. The redactor comes first because the event already
    /// carries source text a secret may be written in.
    pub fn new(events: Option<Events>, lf: &LoadedFeature, redactor: Redactor) -> Self {
        let Some(events) = events else {
            return Self::off();
        };
        let trace = Self {
            events: Some(events.clone()),
            file: display_path(&lf.path),
            redactor,
            ..Self::off()
        };
        let mut fields = trace.file_fields(lf);
        fields["file"] = trace.file.clone().into();
        events.emit("file_started", fields);
        trace
    }

    /// What `file_started` says of a feature, without the `file`. `bddkit list`
    /// prints the same object, so the two cannot drift apart.
    pub(crate) fn file_fields(&self, lf: &LoadedFeature) -> Value {
        let feature = &lf.feature;
        let mut fields = json!({
            "name": self.redactor.mask(&feature.name),
            "tags": self.tags(lf.own_tags(feature.position.line).iter().map(|(name, _)| name.as_str())),
        });
        self.put(
            &mut fields,
            "description",
            lf.description(feature.position.line).unwrap_or(""),
        );
        self.put(
            &mut fields,
            "comment",
            lf.annotations.comment(feature.position.line).unwrap_or(""),
        );
        if let Some(background) = &feature.background {
            fields["background"] = self.element(
                background.position.line,
                &background.name,
                lf.description(background.position.line).unwrap_or(""),
                lf.annotations.comment(background.position.line),
            );
        }
        fields
    }

    fn mask_strings(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.redactor.mask(text),
            Value::Array(items) => items.iter_mut().for_each(|v| self.mask_strings(v)),
            Value::Object(fields) => fields.values_mut().for_each(|v| self.mask_strings(v)),
            _ => {}
        }
    }

    /// Inserts `text`, masked, unless nothing is left of it: the stream leaves
    /// out a field that would be empty rather than writing `""` or `null`.
    fn put(&self, fields: &mut Value, key: &str, text: &str) {
        let text = self.redactor.mask(text);
        if !text.is_empty() {
            fields[key] = text.into();
        }
    }

    /// Metadata of a Background, Rule or Examples block; empty text is omitted.
    fn element(&self, line: usize, name: &str, description: &str, comment: Option<&str>) -> Value {
        let mut element = json!({"line": line});
        self.put(&mut element, "name", name);
        self.put(&mut element, "description", description);
        self.put(&mut element, "comment", comment.unwrap_or(""));
        element
    }

    /// Tag names as a reader of the source sees them, with the `@`.
    pub(crate) fn tags<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<String> {
        names
            .map(|name| self.redactor.mask(&format!("@{name}")))
            .collect()
    }

    pub fn scenario_started(
        &mut self,
        lf: &LoadedFeature,
        sc: ScenarioRef<'_>,
        ex: &ExpandedScenario,
    ) {
        let Some(events) = &self.events else { return };
        self.scenario = self.scenarios;
        self.scenarios += 1;
        self.steps = 0;
        self.open.clear();
        self.modes.clear();
        self.marked = false;
        self.tagged = lf
            .effective_tags(sc, ex.examples_line)
            .iter()
            .any(|(name, _)| *name == "evidence");
        *self.held() = Held::default();
        (self.started, self.live, self.deferred) = (0, 0, 0);
        let mut fields = self.scenario_fields(lf, sc, ex);
        fields["file"] = self.file.clone().into();
        fields["scenario"] = self.scenario.into();
        events.emit("scenario_started", fields);
    }

    /// What `scenario_started` says of one scenario or example row, without the
    /// `file` and the run's `scenario` ordinal. `bddkit list` prints the same
    /// object, so the two cannot name a field differently.
    pub(crate) fn scenario_fields(
        &self,
        lf: &LoadedFeature,
        sc: ScenarioRef<'_>,
        ex: &ExpandedScenario,
    ) -> Value {
        let tags = lf
            .effective_tags(sc, ex.examples_line)
            .into_iter()
            .map(|(name, _)| name);
        let mut fields = json!({
            "name": self.redactor.mask(&ex.name),
            "line": ex.line, "tags": self.tags(tags),
        });
        if let Some(example) = ex.example {
            fields["example"] = example.into();
        }
        if ex.template.is_some() {
            fields["template"] = true.into();
        }
        self.put(
            &mut fields,
            "description",
            lf.description(ex.line).unwrap_or(""),
        );
        self.put(
            &mut fields,
            "comment",
            lf.annotations.comment(ex.line).unwrap_or(""),
        );
        if let Some(rule) = sc.rule {
            let mut element = self.element(
                rule.position.line,
                &rule.name,
                lf.description(rule.position.line).unwrap_or(""),
                lf.annotations.comment(rule.position.line),
            );
            if let Some(bg) = &rule.background {
                element["background"] = self.element(
                    bg.position.line,
                    &bg.name,
                    lf.description(bg.position.line).unwrap_or(""),
                    lf.annotations.comment(bg.position.line),
                );
            }
            fields["rule"] = element;
        }
        let block = ex.examples_line.and_then(|line| {
            sc.scenario
                .examples
                .iter()
                .find(|e| e.position.line == line)
        });
        if let Some(block) = block {
            let line = block.position.line;
            fields["examples"] = self.element(
                line,
                block.name.as_deref().unwrap_or(""),
                lf.description(line).unwrap_or(""),
                lf.annotations.comment(line),
            );
        }
        if let Some(row) = ex.row_line {
            fields["row_line"] = json!(row);
        }
        fields
    }

    /// A failed scenario's deferred evidence is written first, unless the run
    /// was `interrupted`: a scenario stopped by a signal did not fail.
    pub fn scenario_finished(
        &self,
        failure: Option<(&str, FailureKind)>,
        duration: Duration,
        interrupted: bool,
    ) {
        let Some(events) = &self.events else { return };
        let held = std::mem::take(&mut *self.held());
        let flush = failure.is_some() && !interrupted;
        if flush {
            // Files first, so an event never points at one not yet complete.
            // ponytail: a file that cannot be written leaves its reference
            // dangling; inline it like `text` does if that ever bites.
            // Masked again with the set as it stands now: a value can become a
            // secret after the step that sent it, and these are emitted now.
            for (path, text) in held.files {
                let _ = path
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&path, self.redactor.mask(&text)));
            }
            for (kind, mut fields) in held.events {
                self.mask_strings(&mut fields);
                events.emit(kind, fields);
            }
        }
        let recorded = self.live + if flush { self.deferred } else { 0 };
        let coverage = match recorded {
            0 => "none",
            n if n == self.started => "full",
            _ => "partial",
        };
        let mut fields = json!({
            "file": self.file, "scenario": self.scenario,
            "status": if failure.is_some() { "failed" } else { "passed" },
            "duration_us": micros(duration),
            "failure": failure.map(|(text, _)| self.redactor.mask(text)),
            "evidence": coverage,
        });
        if let Some((_, kind)) = failure {
            fields["failure_kind"] = kind.as_str().into();
        }
        events.emit("scenario_finished", fields);
    }

    /// Numbers the step, whatever its depth, and makes it the caller of every
    /// step started before it finishes.
    /// `vars` are the resolved slots as `[expression, value]` pairs, already
    /// masked; they are written only with `--evidence`, and only if any.
    /// `target` is what the text resolved to, `None` if it did not resolve.
    pub fn step_started(
        &mut self,
        keyword: &str,
        text: &str,
        origin: Origin<'_>,
        source: &Path,
        vars: Vec<Value>,
        matched: Option<Matched>,
    ) {
        let Some(events) = &self.events else { return };
        let step = self.steps;
        self.steps += 1;
        let mode = self.decide();
        self.started += 1;
        match mode {
            Mode::Live => self.live += 1,
            Mode::Deferred => self.deferred += 1,
            Mode::Off => {}
        }
        let mut fields = json!({
            "file": self.file, "scenario": self.scenario, "step": step,
            "keyword": keyword, "text": self.redactor.mask(text), "line": origin.line,
        });
        if let Some(parent) = self.open.last() {
            fields["parent"] = (*parent).into();
            fields["source"] = display_path(source).into();
        }
        if let Some(Matched { target, definition }) = matched {
            let (role, negative) = match target.own_kind() {
                None => ("call", false),
                Some(StepKind::Action) => ("action", false),
                Some(StepKind::Assertion { negative, .. }) => ("assertion", negative),
            };
            fields["role"] = role.into();
            if negative {
                fields["negative"] = true.into();
            }
            if target.is_utility() {
                fields["utility"] = true.into();
            }
            if let Some(Definition { kind, file, line }) = definition {
                fields["definition"] = json!({"kind": kind, "file": file, "line": line});
            }
        }
        if let Some(index) = origin.index {
            fields["index"] = index.into();
        }
        if !vars.is_empty() {
            match mode {
                Mode::Live => fields["vars"] = vars.into(),
                // `step_started` cannot wait for the scenario's outcome.
                Mode::Deferred => self.held().events.push((
                    "vars",
                    json!({
                        "file": self.file, "scenario": self.scenario, "step": step,
                        "vars": vars, "deferred": true,
                    }),
                )),
                Mode::Off => {}
            }
        }
        self.put(&mut fields, "comment", origin.comment.unwrap_or(""));
        self.open.push(step);
        self.modes.push(mode);
        events.emit("step_started", fields);
    }

    /// Closes the innermost step in flight. `warnings` are those raised while
    /// it ran, nested steps' included.
    /// `failed` is the class of the step's failure, `None` for a pass.
    pub fn step_finished(
        &mut self,
        failed: Option<FailureKind>,
        duration: Duration,
        warnings: &[String],
    ) {
        let Some(events) = &self.events else { return };
        let Some(step) = self.open.pop() else { return };
        self.modes.pop();
        let mut fields = json!({
            "file": self.file, "scenario": self.scenario, "step": step,
            "status": if failed.is_none() { "passed" } else { "failed" },
            "duration_us": micros(duration),
            "warnings": warnings.iter().map(|w| self.redactor.mask(w)).collect::<Vec<_>>(),
        });
        if let Some(kind) = failed {
            fields["kind"] = kind.as_str().into();
        }
        // Taken, not read: a built-in that is not polled sets nothing, and
        // neither does the caller of this step.
        if let Some((attempts, mode)) = self.dispatch.take() {
            fields["attempts"] = attempts.into();
            fields["poll"] = mode.as_str().into();
        }
        events.emit("step_finished", fields);
    }

    pub fn step_skipped(
        &mut self,
        keyword: &str,
        text: &str,
        line: usize,
        source: &Path,
        comment: Option<&str>,
    ) {
        let Some(events) = &self.events else { return };
        let step = self.steps;
        self.steps += 1;
        let mut fields = self.location(line, source);
        fields["step"] = step.into();
        fields["keyword"] = self.redactor.mask(keyword).into();
        fields["text"] = self.redactor.mask(text).into();
        self.put(&mut fields, "comment", comment.unwrap_or(""));
        events.emit("step_skipped", fields);
    }

    fn location(&self, line: usize, source: &Path) -> Value {
        let mut fields = json!({"file": self.file, "scenario": self.scenario, "line": line});
        if let Some(parent) = self.open.last() {
            fields["parent"] = (*parent).into();
            fields["source"] = self.redactor.mask(&display_path(source)).into();
        }
        fields
    }

    /// Annotations share the enclosing include's location but never consume a
    /// step number or become the parent of executable steps.
    pub fn annotation(
        &self,
        item: &crate::annotate::Item,
        source: &Path,
        registry: &crate::steps::Registry,
    ) {
        let Some(events) = &self.events else { return };
        match item {
            crate::annotate::Item::Disabled {
                line,
                keyword,
                text,
                comment,
            } => {
                let mut fields = self.location(*line, source);
                fields["keyword"] = self.redactor.mask(keyword).into();
                fields["text"] = self
                    .redactor
                    .mask(&registry.display_text(text, &self.redactor))
                    .into();
                self.put(&mut fields, "comment", comment);
                events.emit("step_disabled", fields);
            }
            crate::annotate::Item::Section { line, title, note } => {
                let mut fields = self.location(*line, source);
                fields["title"] = self.redactor.mask(title).into();
                self.put(&mut fields, "note", note);
                events.emit("section", fields);
            }
            crate::annotate::Item::Step { .. } => {}
        }
    }
}

/// Text of at most this many bytes stays in the event; `bddkit-exec` applies
/// the same limit to what it returns.
pub(crate) const INLINE_LIMIT: usize = 16 * 1024;

/// A reference to masked text written under the artifact root. A file that
/// cannot be written leaves the head of the text inline, marked, rather than
/// a long body in the event.
fn written(artifacts: &Artifacts, masked: &str, file_name: &str) -> Value {
    match artifacts.write(file_name, masked.as_bytes()) {
        Ok(path) => {
            json!({"path": path, "size": masked.len(), "media_type": media_type(file_name)})
        }
        Err(error) => {
            let mut cut = INLINE_LIMIT;
            while !masked.is_char_boundary(cut) {
                cut -= 1;
            }
            format!("{}… [not written to a file: {error}]", &masked[..cut]).into()
        }
    }
}

impl Trace {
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

#[cfg(test)]
mod tests;
