//! What the host does with a plugin's reply before it reads the reply's
//! error: registers everything sensitive in it, in a fixed order, and sorts
//! its diagnostics into the shapes the host renders.
//!
//! The order is the point. A `not_yet` message may quote a body that the same
//! reply's `scan` reveals, so the secrets, the `scan` items and the sensitive
//! fields of the `json` and `http` diagnostics all join the set first, on
//! every status, even for a reply whose diagnostics are then dropped.

use super::abi::{Diagnostic, DispatchResult, HookReply};
use super::library::Hook;
use crate::diagnostic::{HttpDiagnostic, SqlDiagnostic};
use crate::events::Trace;
use crate::failure::FailureKind;
use crate::privacy::Redactor;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

use super::Plugins;
use crate::world::World;

/// A diagnostic whose text, title and kind are all plain strings: the shape
/// every plugin of ABI 3 sends.
#[derive(Debug, Clone)]
pub struct Plain {
    pub title: String,
    pub kind: String,
    pub content: Option<String>,
    pub path: Option<String>,
    pub media_type: Option<String>,
    pub url: Option<String>,
    pub started_at_unix_ms: Option<i64>,
    pub in_dump: bool,
    /// The instance the diagnostic concerns; absent: the selected one.
    pub resource: Option<String>,
}

/// One diagnostic of a reply, ready to dump and to emit.
#[derive(Debug, Clone)]
pub enum Shown {
    Http {
        diagnostic: HttpDiagnostic,
        title: Option<String>,
    },
    Sql {
        diagnostic: SqlDiagnostic,
        title: Option<String>,
    },
    Plain(Plain),
}

/// Registers what `result` reveals and returns its diagnostics. `selected` is
/// the instance a diagnostic without a `resource` concerns. A shape that does
/// not fit is an `Err` that quotes nothing, returned only after everything
/// that could be registered was.
pub fn absorb(
    result: &DispatchResult,
    redactor: &Redactor,
    selected: &str,
) -> Result<Vec<Shown>, String> {
    for secret in &result.secrets {
        redactor.secret(secret);
    }
    let mut refused = None;
    for item in &result.scan {
        if let Err(why) = item.register(redactor) {
            refused.get_or_insert(why);
        }
    }
    let mut shown = Vec::with_capacity(result.diagnostics.len());
    for diagnostic in &result.diagnostics {
        match one(diagnostic, redactor, selected) {
            Ok(item) => shown.push(item),
            Err(why) => {
                refused.get_or_insert(why);
            }
        }
    }
    match refused {
        // The plugin's own words come with the refusal: they are what the
        // tester needs, and everything the reply revealed is registered.
        Some(why) => Err(match &result.error {
            Some(error) => {
                format!("the plugin's reply was refused: {why}; the plugin said: {error}")
            }
            None => format!("the plugin's reply was refused: {why}"),
        }),
        None => Ok(shown),
    }
}

fn one(diagnostic: &Diagnostic, redactor: &Redactor, selected: &str) -> Result<Shown, String> {
    let in_dump = diagnostic.in_dump.unwrap_or(true);
    let resource = diagnostic.resource.as_deref().unwrap_or(selected);
    let title = diagnostic.title.clone();
    match (&diagnostic.content, diagnostic.kind.as_str()) {
        (Some(content @ Value::Object(_)), "http") => {
            let diagnostic = HttpDiagnostic::from_plugin(content, resource, in_dump)?;
            diagnostic.register(redactor);
            Ok(Shown::Http { diagnostic, title })
        }
        (Some(content @ Value::Object(_)), "sql") => {
            let diagnostic = SqlDiagnostic::from_plugin(content, resource)?;
            Ok(Shown::Sql { diagnostic, title })
        }
        (content, kind) => {
            let content = match content {
                None => None,
                Some(Value::String(text)) => Some(text.clone()),
                Some(_) => {
                    return Err(
                        "a diagnostic's content is an object only for the kinds http and sql, \
                         and a string for every other"
                            .into(),
                    );
                }
            };
            let title =
                title.ok_or("a diagnostic has no title, which only http and sql may omit")?;
            if kind == "json"
                && let Some(text) = &content
            {
                redactor.register(&redactor.json_hits(text));
            }
            Ok(Shown::Plain(Plain {
                title,
                kind: diagnostic.kind.clone(),
                content,
                path: diagnostic.path.clone(),
                media_type: diagnostic.media_type.clone(),
                url: diagnostic
                    .url
                    .as_ref()
                    .and_then(Value::as_str)
                    .map(str::to_string),
                started_at_unix_ms: diagnostic
                    .started_at_unix_ms
                    .as_ref()
                    .and_then(Value::as_i64),
                in_dump,
                resource: diagnostic.resource.clone(),
            }))
        }
    }
}

/// `http(s)://` and something after it. The host never fetches it.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["http://", "https://"].iter().any(|scheme| {
        lower
            .strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    })
}

impl Shown {
    /// The text this diagnostic adds to the failure dump: masked by position
    /// where its structure allows, then by value. `None` for one that is
    /// evidence only, and for `sql`, which the dump never shows.
    pub fn dump(&self, redactor: &Redactor) -> Option<String> {
        match self {
            Self::Http { diagnostic, .. } => diagnostic.dump(redactor),
            Self::Plain(plain) if plain.in_dump => {
                let mut out = format!("--- {} ({}) ---", plain.title, plain.kind);
                if let Some(content) = &plain.content {
                    out.push('\n');
                    out.push_str(&if plain.kind == "json" {
                        redactor.mask_json(content)
                    } else {
                        redactor.mask(content)
                    });
                }
                if let Some(path) = &plain.path {
                    out.push_str(&format!("\n{path}"));
                }
                Some(out)
            }
            Self::Sql { .. } | Self::Plain(_) => None,
        }
    }

    /// Emits the `evidence` event of this diagnostic (nothing without
    /// evidence); returns what could not be done, as warnings.
    pub fn emit(
        &self,
        trace: &Trace,
        group: &str,
        instance: &str,
        dispatch_dir: &Path,
    ) -> Vec<String> {
        match self {
            Self::Http { diagnostic, title } => {
                trace.http_in(group, diagnostic, title.as_deref());
                Vec::new()
            }
            Self::Sql { diagnostic, title } => {
                trace.sql_in(group, diagnostic, title.as_deref());
                Vec::new()
            }
            Self::Plain(plain) => trace.diagnostic(
                group,
                plain.resource.as_deref().unwrap_or(instance),
                dispatch_dir,
                plain,
            ),
        }
    }
}

/// The dump texts of a failing reply's diagnostics, in order.
pub fn dumps(shown: &[Shown], redactor: &Redactor) -> Vec<String> {
    shown
        .iter()
        .filter_map(|item| item.dump(redactor))
        .collect()
}

/// The class a failing reply names, and the warning to show when it names one
/// the host does not know (once per run and value): that counts as absent, so
/// the caller falls back to today's class. `plugin`, `reset` and `panic` are
/// the host's own and cannot be named.
pub fn class(result: &DispatchResult, plugins: &Plugins) -> (Option<FailureKind>, Option<String>) {
    let Some(value) = &result.class else {
        return (None, None);
    };
    let known = match value.as_str() {
        Some("assertion") => Some(FailureKind::Assertion),
        Some("transport") => Some(FailureKind::Transport),
        Some("db_connection") => Some(FailureKind::DbConnection),
        Some("db_statement") => Some(FailureKind::DbStatement),
        Some("input") => Some(FailureKind::Input),
        Some("unclassified") => Some(FailureKind::Unclassified),
        _ => None,
    };
    if known.is_some() {
        return (known, None);
    }
    let named: String = value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
        .chars()
        .take(40)
        .collect();
    let note = plugins.first_unknown_class(&named).then(|| {
        format!("a plugin replied with the failure class {named:?}, which is not one it may name; it counts as absent")
    });
    (None, note)
}

/// One item of a reply's `output`.
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum Out {
    Headers {
        title: String,
        headers: Vec<(String, String)>,
        #[serde(default)]
        sensitive_headers: Vec<String>,
    },
    Text {
        text: String,
        #[serde(default)]
        syntax: Option<String>,
    },
}

/// The `output` items of a reply. An item that fits neither shape is refused
/// with a message that quotes nothing.
pub fn outputs(result: &DispatchResult) -> Result<Vec<Out>, String> {
    result
        .output
        .iter()
        .map(|item| {
            serde_json::from_value(item.clone())
                .map_err(|_| "an output item fits neither shape of text or headers".to_string())
        })
        .collect()
}

/// Prints the items to stderr in one write, rendered as the debug prints are
/// and masked once more over the whole text, as `debug_eprintln!` does: a
/// title or a header name is no more exempt than a body. A `json` text is
/// pretty-printed first when it parses.
pub fn print_output(items: &[Out], redactor: &Redactor) {
    if items.is_empty() {
        return;
    }
    let lines: Vec<String> = items
        .iter()
        .map(|item| match item {
            Out::Text { text, syntax } => {
                let syntax = syntax
                    .as_deref()
                    .filter(|s| matches!(*s, "json" | "xml" | "html"));
                let pretty;
                let text = match (syntax, serde_json::from_str::<Value>(text)) {
                    (Some("json"), Ok(value)) => {
                        pretty =
                            serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.clone());
                        &pretty
                    }
                    _ => text,
                };
                crate::steps::debug::render_text(redactor, syntax, text)
            }
            Out::Headers {
                title,
                headers,
                sensitive_headers,
            } => crate::steps::debug::render_headers(redactor, title, headers, sensitive_headers),
        })
        .collect();
    eprintln!("{}", redactor.mask(&lines.join("\n")));
}

/// Registers what a passing reply's variables reveal, without publishing them.
pub fn register_vars(redactor: &Redactor, result: &DispatchResult) {
    for (name, value) in result.vars.iter().chain(&result.global_vars) {
        redactor.variable(name, value);
    }
}

/// Publishes a passing reply's variables: `vars` into the current frame, then
/// `global_vars` like `set variable … global`. A name in both ends as
/// `global_vars` says, so `vars` skips it: a frame value would shadow the
/// global one, and the shadowing warning would fire on what this reply made.
pub fn publish_vars(world: &mut World, result: &mut DispatchResult) {
    let globals = std::mem::take(&mut result.global_vars);
    for (name, value) in std::mem::take(&mut result.vars) {
        if globals.contains_key(&name) {
            // Never stored, but a value under a sensitive name is still one
            // the reply revealed.
            world.redactor.variable(&name, &value);
        } else {
            world.vars.set(&name, value);
        }
    }
    for (name, value) in globals {
        // Infallible: `set_variable` returns a `Result` for the step table.
        let _ = crate::steps::vars::set_variable(world, &name, &value, true);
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
/// reveals is registered like a dispatch reply's, and nothing is emitted: a
/// context is console text, never evidence. A reply that is NULL, malformed,
/// an error or of a shape that does not fit becomes one line and never
/// changes the failure; the line quotes none of the reply except an error the
/// plugin states in its own envelope, which the caller masks.
pub fn context_dumps(
    replies: Vec<(String, Result<String, String>)>,
    redactor: &Redactor,
) -> Vec<String> {
    let mut dumps = Vec::new();
    for (name, reply) in replies {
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
                let _ = absorb(&salvaged, redactor, "");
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
        let absorbed = absorb(&result, redactor, "");
        if parsed.ok == Some(false) || parsed.error.is_some() {
            let why = parsed
                .error
                .as_deref()
                .unwrap_or("the plugin reported a failure");
            dumps.push(unavailable(why));
            continue;
        }
        match absorbed {
            Ok(shown) => dumps.extend(self::dumps(&shown, redactor)),
            Err(why) => dumps.push(unavailable(&why)),
        }
    }
    dumps
}

/// One answered end hook, as `Plugins::end_hooks` returns it. `reply` is the
/// raw reply or why there is none, and quotes nothing of it.
pub struct HookCall {
    pub group: String,
    pub instance: String,
    /// The `artifacts_dir` the hook was given.
    pub dir: std::path::PathBuf,
    pub reply: Result<String, String>,
}

impl Plugins {
    /// Whether the plugin of `lib` exports `hook`.
    pub fn exports_hook(&self, hook: Hook, lib: usize) -> bool {
        self.libs[lib].has_hook(hook)
    }

    /// Calls `hook` for each named handle whose plugin exports it, one fresh
    /// artifact directory each. A handle that is not registered is skipped: an
    /// interrupt's early shutdown may already have dropped it, and a hook must
    /// not reach an instance that is gone. Blocking FFI.
    pub fn end_hooks(
        &self,
        hook: Hook,
        handles: &[(usize, u64)],
        artifacts: &crate::artifacts::Artifacts,
    ) -> Vec<HookCall> {
        let mut calls = Vec::new();
        for (lib, handle) in handles {
            let library = &self.libs[*lib];
            if !library.has_hook(hook) {
                continue;
            }
            let Some((group, instance)) = self.registry.name((*lib, *handle)) else {
                continue;
            };
            let dir = artifacts.next_dir();
            let request = serde_json::json!({ "artifacts_dir": dir.display().to_string() });
            let reply = library
                .end_hook(hook, *handle, &request.to_string())
                .map_or_else(
                    || Err("it exports no such hook".to_string()),
                    |reply| reply.map_err(|error| format!("{error:#}")),
                );
            calls.push(HookCall {
                group,
                instance,
                dir,
                reply,
            });
        }
        calls
    }
}

/// What a hook's reply yields: the media to emit and the warnings to print.
/// Everything the reply reveals is registered first, on any `ok`; then each
/// diagnostic stands or falls alone, so a refused one never costs the video
/// beside it. A hook returns file references only: `content`, an `http` or
/// `sql` diagnostic, and a diagnostic with neither a `path` nor a `url` (or
/// both) are warnings and are not written. Nothing quotes a url or a path.
pub fn absorb_hook(raw: &str, redactor: &Redactor, selected: &str) -> (Vec<Plain>, Vec<String>) {
    let reply = HookReply::parse(raw);
    for secret in &reply.secrets {
        redactor.secret(secret);
    }
    let mut warnings = Vec::new();
    if reply.malformed {
        warnings.push("it returned a malformed reply".to_string());
    } else if !reply.ok {
        warnings.push(format!(
            "it failed: {}",
            reply.error.as_deref().unwrap_or("no message")
        ));
    }
    if reply.unreadable > 0 {
        warnings.push(format!("{} diagnostics did not parse", reply.unreadable));
    }
    let mut media = Vec::new();
    // A reply that is no envelope yields its secrets and a warning, no media.
    let diagnostics = if reply.malformed {
        &[][..]
    } else {
        &reply.diagnostics[..]
    };
    for diagnostic in diagnostics {
        match one_media(diagnostic, redactor, selected) {
            Ok(item) => media.push(item),
            Err(why) => warnings.push(why),
        }
    }
    (media, warnings)
}

fn one_media(
    diagnostic: &Diagnostic,
    redactor: &Redactor,
    selected: &str,
) -> Result<Plain, String> {
    if diagnostic.content.is_some() || matches!(diagnostic.kind.as_str(), "http" | "sql") {
        return Err("a diagnostic with content is not supported here and is not written".into());
    }
    if diagnostic.path.is_some() == diagnostic.url.is_some() {
        return Err("a diagnostic names exactly one of path and url".into());
    }
    if let Some(url) = &diagnostic.url
        && !url.as_str().is_some_and(is_web_url)
    {
        return Err("a diagnostic's url must be a string, http or https".into());
    }
    match one(diagnostic, redactor, selected)? {
        Shown::Plain(plain) => Ok(plain),
        Shown::Http { .. } | Shown::Sql { .. } => Err("a diagnostic is not a file".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absorbed(reply: &str) -> (Vec<Plain>, Vec<String>) {
        absorb_hook(reply, &Redactor::disabled(), "main")
    }

    #[test]
    fn only_http_and_https_urls_are_web_urls() {
        assert!(is_web_url("http://a.test/v.mp4") && is_web_url("HTTPS://a.test"));
        for bad in [
            "ftp://a.test",
            "file:///tmp/v.mp4",
            "https://",
            "a.test",
            "",
        ] {
            assert!(!is_web_url(bad), "{bad}");
        }
    }

    #[test]
    fn a_hook_keeps_each_file_reference_and_warns_of_the_rest_without_quoting() {
        let (media, warnings) = absorbed(
            r#"{"ok":true,"diagnostics":[
                {"kind":"video","title":"V","path":"v.mp4"},
                {"kind":"video","title":"L","url":"https://a.test/v.mp4?token=quoted-secret"},
                {"kind":"text","title":"T","content":"quoted-content"},
                {"kind":"video","title":"F","url":"ftp://a.test/quoted-ftp"},
                {"kind":"video","title":"Both","path":"v.mp4","url":"https://a.test/v.mp4"},
                {"kind":"video","title":"Neither"},
                {"kind":"video","path":"v.mp4"}
            ]}"#,
        );
        let titles: Vec<_> = media.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles, ["V", "L"]);
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        let text = warnings.join("\n");
        assert!(!text.contains("quoted"), "{text}");
    }

    #[test]
    fn a_dispatch_reply_with_a_url_key_of_any_value_is_not_refused() {
        for extra in [
            r#""url": "file:///x""#,
            r#""url": 5"#,
            r#""started_at_unix_ms": "x""#,
            r#""started_at_unix_ms": 1.5"#,
        ] {
            let reply: DispatchResult = serde_json::from_str(&format!(
                r#"{{"status":"passed","diagnostics":[{{"kind":"text","title":"t","content":"c",{extra}}}]}}"#
            ))
            .expect("parses");
            let shown = absorb(&reply, &Redactor::disabled(), "main").expect("accepted");
            assert_eq!(shown.len(), 1, "{extra}");
        }
    }

    #[test]
    fn a_malformed_hook_reply_yields_no_media_but_still_its_secrets() {
        let redactor = Redactor::new(
            &crate::privacy::Privacy::default(),
            crate::privacy::Secrets::new(1),
        );
        let (media, warnings) = absorb_hook(
            r#"{"secrets":["a-secret-value"],"diagnostics":[{"kind":"video","title":"V","path":"v.mp4"}]}"#,
            &redactor,
            "main",
        );
        assert!(media.is_empty());
        assert_eq!(warnings, ["it returned a malformed reply"]);
        assert_eq!(redactor.mask("x a-secret-value y"), "x *** y");
    }

    #[test]
    fn a_hook_url_that_is_not_a_web_string_is_a_warning() {
        let (media, warnings) = absorbed(
            r#"{"ok":true,"diagnostics":[{"kind":"video","title":"N","url":5},{"kind":"video","title":"V","url":"https://a.test/v.mp4","started_at_unix_ms":"x"}]}"#,
        );
        assert_eq!(media.len(), 1);
        assert_eq!(media[0].started_at_unix_ms, None);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn a_failed_hook_still_yields_its_media_and_one_warning() {
        let (media, warnings) = absorbed(
            r#"{"ok":false,"error":"it broke","diagnostics":[{"kind":"video","title":"V","path":"v.mp4"}]}"#,
        );
        assert_eq!(media.len(), 1);
        assert_eq!(warnings, ["it failed: it broke"]);
    }
}
