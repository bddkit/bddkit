//! Everything that crosses the FFI boundary. Only JSON strings cross it:
//! `rustc` has no stable ABI, so the contract is a documented JSON schema
//! plus the C representation of a pointer, and nothing else.
//!
//! None of these types set `deny_unknown_fields`: a newer plugin may send
//! extra keys an older host doesn't know about yet, and those must be
//! ignored rather than fail the parse. This is the opposite choice from
//! `src/options.rs`, which deliberately rejects unknown keys to catch a typo
//! in hand-written YAML — that asymmetry is intentional, not an oversight to
//! "clean up".

use crate::steps::expression::Compiled;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The newest ABI generation this host speaks; it loads every plugin reporting
/// a number from `ABI_MIN` to this one, and refuses the rest.
///
/// The rule for a change: a compatible one raises only `ABI_VERSION`, an
/// incompatible one raises `ABI_MIN` too. Compatible means an optional key or
/// symbol with a default, or a request field an older plugin can ignore
/// without harm. Incompatible means removing or renaming a field or symbol,
/// changing its meaning, or adding a request field a plugin must honour. The
/// host never gates an addition on the number a plugin reports: a plugin
/// built for an older generation does not send the new keys or export the new
/// symbols, and gets each addition's default.
///
/// 2: the dispatch request gained `evidence`, the reply `secrets`, a
/// diagnostic `media_type` and a step spec `secret_groups` (#90). Each is
/// optional on its own; the generation moved once, for the lot, so a plugin
/// that sends `secrets` can rely on a host that reads them.
///
/// 3: the request's `vars`, the spec's `wants_vars` and `raw_docstring`, and
/// an optional `bddkit_validate_step` (#55), moved once for the lot.
///
/// 4: the first generation of the range (#205). It adds nothing by itself;
/// every later optional key of the phase builds on it: a step spec's
/// `expression`, `reads`, `writes` and `sets_vars` (#206), structured
/// diagnostics and `scan` (#207), the dispatch keys `instance`, `attempt`,
/// `source_dir`, `class`, `options_instance`, `output` and `global_vars`
/// (#208), `handle_scope`, `eager_init`, `deprecated` and
/// `bddkit_select_instance` (#209), `bddkit_failure_context` (#210), and
/// `secrets` and `detail` in the config replies (#211).
///
/// 5: a step spec's `negative` (#311).
///
/// 6: the optional `bddkit_scenario_end` and `bddkit_file_end`, a diagnostic's
/// `url` and `started_at_unix_ms`, and the kind `video` (#358).
///
/// 7: a step spec's `utility` (#377).
///
/// 8: the request's `context_evidence` and, in a failure context, a
/// diagnostic's `evidence` (bddkit/bddkit-browser#79).
pub const ABI_VERSION: u32 = 8;

/// The oldest ABI generation this host still loads.
pub const ABI_MIN: u32 = 3;

/// A message used whenever a plugin reports failure without giving a reason.
const NO_MESSAGE: &str = "the plugin reported a failure with no message";

/// The loader must never silently treat a manifest declaring `PerWorker` as
/// `Shared`: that would hand an instance the plugin declared is *not*
/// thread-safe to several concurrent workers at once — a data race inside
/// someone else's cdylib, surfacing as a flaky suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Concurrency {
    /// One instance serves the whole run; the plugin guarantees its handle is
    /// safe to call from several workers at once.
    #[default]
    Shared,
    /// One instance per feature file: the plugin's state is never touched by
    /// two workers at once, so it may keep per-scenario state at any
    /// concurrency.
    ///
    /// The value set is closed on purpose: a scheduling mode the host does not
    /// implement cannot be degraded into one it does, so a new mode comes with
    /// an `ABI_MIN` bump rather than with a tolerant parse.
    PerWorker,
}

/// How many instances of a group one handle serves. The closed value set is
/// deliberate, as for `Concurrency`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleScope {
    /// One handle per declared instance: the model of ABI 3.
    #[default]
    Instance,
    /// One handle serves every instance of one group, so state that must
    /// survive `I use "<other>" <group>` (the last response) or a handle that
    /// holds every connection can exist.
    Group,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub name: String,
    // Printed by `plugin show`; also makes a manifest without a version a
    // load failure.
    pub version: String,
    pub groups: Vec<String>,
    #[serde(default)]
    pub concurrency: Concurrency,
    /// What the `resources.<group>` body of each claimed group takes, keyed by
    /// group because one manifest may claim several. Optional and defaulted:
    /// a plugin that describes nothing stays fully supported, which is why
    /// `ABI_VERSION` did not move for it (it moved later, once, for #90).
    ///
    ///
    /// A key naming a group the manifest does not claim is a load error
    /// (`library::check_field_groups`), for the same reason an unclaimed step
    /// group is.
    #[serde(default)]
    pub fields: BTreeMap<String, Vec<ConfigField>>,
    /// The config body an instance of a group takes when the suite declares
    /// no `resources.<group>` section at all, keyed by group. The host then
    /// synthesizes one instance named `default` from it — validated at load
    /// like a declared one, and the group default by the one-instance rule.
    /// Any declared section, even an empty map, switches this off for that
    /// group. Same claim rule as `fields` (`library::check_implicit_groups`).
    #[serde(default)]
    pub implicit_instance: BTreeMap<String, serde_json::Value>,
    /// See `HandleScope`. Applies to every group the manifest claims.
    #[serde(default)]
    pub handle_scope: HandleScope,
    /// Groups whose `shared` handle the host initialises at startup, before
    /// the first scenario (`library::check_eager_init`).
    #[serde(default)]
    pub eager_init: Vec<String>,
    /// Former switch-step words, each mapped to the group that replaces it
    /// (`plugin::check_deprecated`).
    #[serde(default)]
    pub deprecated: BTreeMap<String, String>,
}

/// One key of a group's instance config, as the plugin describes it.
///
/// Deliberately **not** JSON Schema: no nesting, no enums, no ranges, no
/// defaults, no validation semantics of any kind. The one thing declared
/// beyond the name is `type`, the FORM of a scalar, and it exists because the
/// host is the one turning a `resource add` flag's text into YAML and cannot
/// do that without knowing whether `false` is a boolean or a string. Anything
/// richer would make the host reason about whether a plugin's config is
/// ACCEPTABLE, which is the boundary `bddkit_validate_config` exists to keep —
/// and since the enforcing half already exists, a second, weaker copy in the
/// manifest could only ever disagree with it.
#[derive(Debug, Clone, Deserialize)]
pub struct ConfigField {
    pub name: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub example: Option<String>,
    /// The FORM of the value, never a constraint on it: `string`, `boolean`,
    /// `number` or `nonscalar`, absent meaning `string`. It says how
    /// `resource add` renders a flag's text into YAML — `false` as a boolean
    /// rather than as `'false'` — and nothing about whether the value is
    /// acceptable, which stays `bddkit_validate_config`'s sole business.
    ///
    /// Kept as text here so the mapping and its refusal live in one place
    /// (`config::Scalar::from_declared`, checked at load), and so a manifest
    /// declaring an unknown name fails with the name in the message rather
    /// than as a serde error about an untagged enum.
    #[serde(default, rename = "type")]
    pub value_type: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Action,
    Assertion,
}

/// A `{param}` in a step effect.
static EFFECT_PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| crate::constant::regex(r"\{([^{}]*)\}"));

#[derive(Debug, Clone, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one bool per optional key of the step spec"
)]
pub struct StepSpec {
    /// A Rust regex. A step declares this or `expression`, exactly one of the
    /// two (`library::prepare_steps`).
    #[serde(default)]
    pub pattern: Option<String>,
    /// A Cucumber expression with bddkit's `{name:type}`, compiled by the
    /// host's one parser, so the step gets what a built-in gets.
    #[serde(default)]
    pub expression: Option<String>,
    pub group: String,
    pub kind: StepKind,
    /// An assertion that passes when something is absent or does not match.
    /// On an action it is a load error (`library::prepare_steps`).
    #[serde(default)]
    pub negative: bool,
    /// The step prepares or waits and says nothing about the behaviour under
    /// test (a browser wait, a screenshot taken for evidence): the stream
    /// marks it `utility` and a viewer may fold it away. Allowed on an action
    /// and on an assertion; an assertion is rarely one. Optional and
    /// defaulted, so a plugin published before the field existed still loads.
    #[serde(default)]
    pub utility: bool,
    /// The author's own one-line help, shown by `bddkit steps list`. Optional
    /// and defaulted, so a plugin published before the field existed still
    /// loads. The host never translates it: localizing a plugin is the
    /// plugin's job, not the host's.
    #[serde(default)]
    pub description: Option<String>,
    /// Capture groups of `pattern` that hold a secret, 1-based like the regex
    /// groups themselves (`[2]` is the second `(...)`). The host hides a
    /// literal one in every step text it shows, registers the value as it
    /// does for `{name:secret}`, and writes `***` for its slot in the stream.
    /// Optional and defaulted; an index no group has is a load error
    /// (`library::check_secret_groups`), and so is the key on an `expression`
    /// step, which writes `{name:secret}` instead.
    #[serde(default)]
    pub secret_groups: Vec<usize>,
    /// The dispatch request carries `vars` for this step, and for no other.
    #[serde(default)]
    pub wants_vars: bool,
    /// The host does not interpolate this step's doc string.
    #[serde(default)]
    pub raw_docstring: bool,
    /// State this step uses, in the plugin's own vocabulary, for `doctor`'s
    /// hints. All three effects are optional, and absent differs from empty: a
    /// step declaring none of them is unknown (`effects`).
    #[serde(default)]
    pub reads: Option<Vec<String>>,
    /// State this step leaves behind, in the same vocabulary as `reads`.
    #[serde(default)]
    pub writes: Option<Vec<String>>,
    /// Variables this step writes: `{name}`, a fixed name, or a trailing `*`
    /// for a family.
    #[serde(default)]
    pub sets_vars: Option<Vec<String>>,
    /// The compiled `expression`, set at load. Never sent by a plugin.
    #[serde(skip)]
    pub compiled: Option<Compiled>,
    /// By argument position, the name an effect may call it: a parameter's or
    /// a named capture group's, `None` for an unnamed or a secret one, and for
    /// every group of a pattern with `secret_groups`. Set at load. Never sent
    /// by a plugin.
    #[serde(skip)]
    pub arg_names: Vec<Option<String>>,
}

/// What a step uses and leaves behind, with its placeholders filled.
#[derive(Debug, PartialEq, Eq)]
pub struct Effects {
    pub reads: Vec<String>,
    pub sets_vars: Vec<String>,
}

impl StepSpec {
    pub fn is_assertion(&self) -> bool {
        matches!(self.kind, StepKind::Assertion)
    }

    /// The text the plugin declared the step with, for a message.
    pub fn declaration(&self) -> &str {
        self.expression
            .as_deref()
            .or(self.pattern.as_deref())
            .unwrap_or_default()
    }

    /// Every template of `reads`, `writes` and `sets_vars`.
    pub fn effect_templates(&self) -> impl Iterator<Item = &String> {
        [&self.reads, &self.writes, &self.sets_vars]
            .into_iter()
            .flatten()
            .flatten()
    }

    fn declares_effects(&self) -> bool {
        self.reads.is_some() || self.writes.is_some() || self.sets_vars.is_some()
    }

    /// `sets_vars` as declared, for a listing: `None` when the step declares
    /// no effect at all (as `effects`), `[]` when it declares only `reads` or
    /// `writes`.
    pub fn declared_sets_vars(&self) -> Option<Vec<String>> {
        self.declares_effects()
            .then(|| self.sets_vars.clone().unwrap_or_default())
    }

    /// The effects of one use of this step, from its RAW arguments: `doctor`
    /// knows no variable's value (invariant 1). `None` when the step is
    /// unknown: it declares no effect at all, or a placeholder's value holds a
    /// `<<slot>>` or an Outline `<column>`, or is absent. A step that declares
    /// only `reads` or `writes` is known, and sets nothing.
    pub fn effects(&self, args: &[String]) -> Option<Effects> {
        if !self.declares_effects() {
            return None;
        }
        let fill = |list: &Option<Vec<String>>| -> Option<Vec<String>> {
            list.iter()
                .flatten()
                .map(|template| self.fill(template, args))
                .collect()
        };
        fill(&self.writes)?;
        Some(Effects {
            reads: fill(&self.reads)?,
            sets_vars: fill(&self.sets_vars)?,
        })
    }

    fn fill(&self, template: &str, args: &[String]) -> Option<String> {
        let mut known = true;
        let filled = EFFECT_PLACEHOLDER.replace_all(template, |captures: &regex::Captures<'_>| {
            let value = self
                .arg_names
                .iter()
                .position(|name| name.as_deref() == Some(&captures[1]))
                .and_then(|index| args.get(index))
                .filter(|value| !value.is_empty() && !value.contains('<'));
            known &= value.is_some();
            value.cloned().unwrap_or_default()
        });
        known.then(|| filled.into_owned())
    }

    /// The `{param}` names one effect template holds.
    pub fn placeholders(template: &str) -> impl Iterator<Item = &str> {
        EFFECT_PLACEHOLDER
            .captures_iter(template)
            .filter_map(|captures| captures.get(1))
            .map(|name| name.as_str())
    }
}

/// The polling options the host resolved for this instance. Serialised for the
/// plugin's information only: the sleep loop itself always stays on the host.
#[derive(Debug, Clone, Serialize)]
pub struct PollingJson {
    pub timeout_secs: u64,
    pub interval_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptionsJson {
    pub polling: PollingJson,
}

impl From<&crate::options::Options> for OptionsJson {
    fn from(options: &crate::options::Options) -> Self {
        Self {
            polling: PollingJson {
                timeout_secs: options.polling.timeout.as_secs(),
                interval_ms: u64::try_from(options.polling.interval.as_millis())
                    .unwrap_or(u64::MAX),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InitRequest<'a> {
    pub group: &'a str,
    pub instance: &'a str,
    pub config: &'a serde_json::Value,
    pub options: OptionsJson,
    /// The run's worker count.
    pub concurrency: usize,
}

/// What `init_instance` receives under `handle_scope: "group"`: every declared
/// instance of the group, not one.
#[derive(Debug, Clone, Serialize)]
pub struct GroupInitRequest<'a> {
    pub group: &'a str,
    pub instances: BTreeMap<&'a str, GroupInstance<'a>>,
    pub concurrency: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupInstance<'a> {
    pub config: &'a serde_json::Value,
    pub options: OptionsJson,
}

#[derive(Debug, Clone, Serialize)]
pub struct DispatchRequest<'a> {
    /// The instance the group's selection names. Authoritative: under
    /// `handle_scope: "group"` the handle does not say which instance a step
    /// is for.
    pub instance: &'a str,
    pub args: &'a [String],
    pub docstring: Option<&'a String>,
    pub table: Option<&'a Vec<Vec<String>>>,
    pub artifacts_dir: String,
    /// The working directory of the feature file this call belongs to. Unlike
    /// `artifacts_dir` the host has already created it: it is one per file and
    /// shared with host steps, not fresh per dispatch.
    pub workspace_dir: String,
    pub debug: bool,
    pub options: OptionsJson,
    /// The run writes the evidence of a PASSING step too (`--evidence`), so a
    /// plugin may attach a screenshot nobody would read otherwise. Sent on
    /// every attempt of a polled assertion.
    pub evidence: bool,
    /// Equal to `evidence`. Its presence tells the plugin that a failure
    /// context diagnostic marked `evidence` reaches the event stream, so the
    /// plugin need not attach that evidence to every `not_yet`.
    pub context_evidence: bool,
    /// The file's variables, for a step whose spec says `wants_vars`; `{}`
    /// for every other step.
    pub vars: BTreeMap<String, VarJson>,
    /// 1-based within the current eventual or held assertion; `1` for a step that is
    /// not polled.
    pub attempt: u64,
    /// The absolute directory of the file the step is written in: the feature
    /// file, the included file, or the macro file for a macro body.
    pub source_dir: String,
}

/// One variable as a plugin that asked for them sees it.
#[derive(Debug, Clone, Serialize)]
pub struct VarJson {
    /// `None` for a variable holding the `<<null>>` sentinel: a plugin never
    /// receives the sentinel's NUL bytes.
    pub value: Option<String>,
    /// Whether the host would mask the value (`Redactor::reveals`).
    pub secret: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Passed,
    NotYet,
    Fatal,
}

/// A diagnostic as the plugin sent it. `content` is kept as JSON so a shape
/// that does not fit is refused by `plugin::reply` with a message that quotes
/// nothing: a typed field would let serde's error text carry the value.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Diagnostic {
    /// Required, except for kinds `http` and `sql`.
    #[serde(default)]
    pub title: Option<String>,
    /// `text | json | http | sql | image`. Not an enum: an unknown kind from a
    /// newer plugin must degrade to "print it as text", never fail the parse.
    pub kind: String,
    /// Text, or for `http` and `sql` an object of the shape in
    /// `docs/design/events-design.md` 9.3.
    #[serde(default)]
    pub content: Option<serde_json::Value>,
    #[serde(default)]
    pub path: Option<String>,
    /// The media type of the file at `path`. When absent the host guesses it
    /// from the file's extension.
    #[serde(default)]
    pub media_type: Option<String>,
    /// The instance the diagnostic concerns; absent: the selected one.
    #[serde(default)]
    pub resource: Option<String>,
    /// A file kept elsewhere, `http(s)` only. The host passes it through and
    /// never fetches it; only a hook's reply turns it into a `media` event.
    /// Kept as JSON like `content`: a dispatch reply of an older plugin may
    /// hold a key of this name with any value, and that must not fail it.
    #[serde(default)]
    pub url: Option<serde_json::Value>,
    /// When the recorded media began, by the clock of the machine bddkit runs
    /// on. Read from a hook's reply only.
    #[serde(default)]
    pub started_at_unix_ms: Option<serde_json::Value>,
    /// False: evidence only, never in the console dump.
    #[serde(default)]
    pub in_dump: Option<bool>,
    /// True, in a failure context reply only: also an `evidence` event of the
    /// failed step. Kept as JSON like `url`, for the same reason.
    #[serde(default)]
    pub evidence: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DispatchResult {
    pub status: Status,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    /// Values the host adds to its filter, on every status: a failing reply
    /// is where a secret is most likely to be quoted. Subject to the same
    /// `privacy.min_length` as any other value.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// What the host checks for sensitive field names, registering what it
    /// finds and printing nothing, on every status.
    #[serde(default)]
    pub scan: Vec<crate::diagnostic::ScanItem>,
    #[serde(default)]
    pub error: Option<String>,
    /// The failure class, on `fatal` and `not_yet`. Kept as JSON: a value the
    /// host does not know counts as absent and must not fail the parse.
    #[serde(default)]
    pub class: Option<serde_json::Value>,
    /// On a `not_yet`: the instance whose polling options govern the poll.
    #[serde(default)]
    pub options_instance: Option<String>,
    /// What the host prints to stderr, kept as JSON for the same reason as
    /// `Diagnostic.content`: an item that does not fit is refused by
    /// `plugin::reply` without quoting it.
    #[serde(default)]
    pub output: Vec<serde_json::Value>,
    /// Written like `set variable … global`, after `vars`; only on `passed`.
    #[serde(default)]
    pub global_vars: BTreeMap<String, String>,
}

impl DispatchResult {
    /// A reply that does not parse as a whole may still have declared
    /// `secrets` and `scan` items, and the message that reports it quotes the
    /// raw reply. Read just those keys so the failure can be masked like any
    /// other; `None` when it declared none, and the caller reports the parse
    /// error as it always did.
    pub fn salvage(reply: &str, message: String) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(reply).ok()?;
        let list = |key: &str| value.get(key).and_then(|v| v.as_array()).cloned();
        let secrets: Vec<String> = list("secrets")
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        let scan: Vec<crate::diagnostic::ScanItem> = list("scan")
            .unwrap_or_default()
            .iter()
            .filter_map(lenient_scan_item)
            .collect();
        // Each diagnostic on its own: one that does not fit must not take the
        // others with it. A bare `http` content still gets registered.
        let diagnostics: Vec<Diagnostic> = list("diagnostics")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|item| {
                serde_json::from_value(item.clone()).ok().or_else(|| {
                    let content = item.get("content").filter(|c| c.is_object())?.clone();
                    Some(Diagnostic {
                        kind: "http".into(),
                        content: Some(content),
                        ..Diagnostic::default()
                    })
                })
            })
            .collect();
        (!secrets.is_empty() || !scan.is_empty() || !diagnostics.is_empty()).then(|| Self {
            status: Status::Fatal,
            vars: BTreeMap::new(),
            diagnostics,
            secrets,
            scan,
            error: Some(message),
            class: None,
            options_instance: None,
            output: Vec::new(),
            global_vars: BTreeMap::new(),
        })
    }

    /// The text of a failing reply: its `error` alone. The diagnostics travel
    /// apart (`plugin::reply`), so a polled assertion's `attempt` event and
    /// the timeout message do not quote a dump.
    pub fn message(&self) -> String {
        self.error.clone().unwrap_or_else(|| NO_MESSAGE.to_string())
    }
}

/// A `scan` item of a malformed reply, read as far as it can be: a `content`
/// that is not a string is registered as its JSON text, a pair that is not two
/// strings is skipped.
fn lenient_scan_item(item: &serde_json::Value) -> Option<crate::diagnostic::ScanItem> {
    serde_json::from_value(item.clone()).ok().or_else(|| {
        Some(crate::diagnostic::ScanItem {
            kind: item.get("kind")?.as_str()?.to_string(),
            content: item
                .get("content")
                .map(|c| c.as_str().map_or_else(|| c.to_string(), str::to_string)),
            pairs: item
                .get("pairs")
                .and_then(|p| p.as_array())
                .into_iter()
                .flatten()
                .filter_map(|p| {
                    Some((
                        p.get(0)?.as_str()?.to_string(),
                        p.get(1)?.as_str()?.to_string(),
                    ))
                })
                .collect(),
        })
    })
}

/// The reply shape for everything that is not a step: configuration validation
/// is not an assertion and must not be able to answer `not_yet`.
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

impl Envelope {
    pub fn into_result(self) -> Result<(), String> {
        if self.ok {
            Ok(())
        } else {
            Err(self.error.unwrap_or_else(|| NO_MESSAGE.to_string()))
        }
    }
}

/// The reply of `bddkit_scenario_end` and `bddkit_file_end`: the envelope plus
/// `diagnostics` and `secrets`. Read leniently and never quoted: a malformed
/// reply, or a diagnostic of it, is counted and the warning names neither.
#[derive(Debug, Clone, Default)]
pub struct HookReply {
    pub ok: bool,
    pub error: Option<String>,
    pub secrets: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    /// Diagnostics that did not parse.
    pub unreadable: usize,
    /// The reply is not an object with a boolean `ok`.
    pub malformed: bool,
}

impl HookReply {
    /// Never fails: `secrets` are read even from a reply that is malformed
    /// otherwise, because the caller registers them before it says anything.
    pub fn parse(reply: &str) -> Self {
        let value: serde_json::Value = serde_json::from_str(reply).unwrap_or_default();
        let list = |key: &str| value.get(key).and_then(|v| v.as_array()).cloned();
        let ok = value.get("ok").and_then(serde_json::Value::as_bool);
        let mut parsed = Self {
            ok: ok == Some(true),
            malformed: ok.is_none(),
            error: value
                .get("error")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            secrets: list("secrets")
                .unwrap_or_default()
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            ..Self::default()
        };
        for item in list("diagnostics").unwrap_or_default() {
            match serde_json::from_value(item) {
                Ok(diagnostic) => parsed.diagnostics.push(diagnostic),
                Err(_) => parsed.unreadable += 1,
            }
        }
        parsed
    }
}

/// The reply of `bddkit_validate_config` and `bddkit_probe_config`: the
/// envelope plus the optional ABI 4 `detail`. `secrets` is read by
/// `Library::config_call` straight from the JSON, whatever `ok` says; `detail` is the one-line text of an `ok` instance's `doctor` row.
#[derive(Debug, Clone, Deserialize)]
pub struct ConfigReply {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

impl ConfigReply {
    /// `Ok` carries the plugin's `detail`, if it gave one (an empty one is none).
    pub fn into_result(self) -> Result<Option<String>, String> {
        if self.ok {
            Ok(self.detail.filter(|detail| !detail.is_empty()))
        } else {
            Err(self.error.unwrap_or_else(|| NO_MESSAGE.to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct InitResponse {
    pub ok: bool,
    #[serde(default)]
    pub handle: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
    /// The instance that failed, under `handle_scope: "group"`.
    #[serde(default)]
    pub instance: Option<String>,
}

/// Why `init_instance` refused, and for which instance when the handle serves
/// a whole group.
#[derive(Debug, Clone)]
pub struct InitFailure {
    pub instance: Option<String>,
    pub error: String,
}

impl InitResponse {
    pub fn into_result(self) -> Result<u64, InitFailure> {
        if self.ok {
            self.handle.ok_or_else(|| InitFailure {
                instance: None,
                error: "the plugin reported ok with no handle".to_string(),
            })
        } else {
            Err(InitFailure {
                instance: self.instance,
                error: self
                    .error
                    .unwrap_or_else(|| "the plugin refused to create the instance".to_string()),
            })
        }
    }
}

#[cfg(test)]
mod tests;
