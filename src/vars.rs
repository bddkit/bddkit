pub(crate) mod clock;

use crate::privacy::Redactor;
use crate::unique::{Generator, parse_kind};
use clock::Scope;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, OnceLock};

/// Frame stack: reads look downward, writes always go to the top.
/// The runner creates one frame per feature file; macro frames arrive in M3.
pub struct VarStack {
    frames: Vec<HashMap<String, String>>,
    globals: HashMap<String, String>,
    /// Names bound from a `secret` macro parameter. Never unmarked when the
    /// frame pops: hiding a later same-named variable too is the safe error.
    secret_names: std::collections::HashSet<String>,
    /// Told every value written under a name with a privacy word in it. A
    /// handle on the file's set, so an `I include` that swaps this whole stack
    /// hands the same one to its replacement.
    redactor: Redactor,
    /// The one reading behind `<<now()>>` and `<<today()>>`, taken at first
    /// use. Shared with every scope a call opens, like `redactor`.
    scenario_now: Arc<OnceLock<i64>>,
}

impl VarStack {
    pub fn new() -> Self {
        Self {
            frames: vec![HashMap::new()],
            globals: HashMap::new(),
            secret_names: std::collections::HashSet::default(),
            redactor: Redactor::disabled(),
            scenario_now: Arc::default(),
        }
    }

    /// The empty scope of an include, a template call or a template row: it
    /// keeps the file's redactor and the scenario's clock reading.
    pub fn child(&self) -> Self {
        Self {
            redactor: self.redactor.clone(),
            scenario_now: Arc::clone(&self.scenario_now),
            ..Self::new()
        }
    }

    /// A new scenario reads the clock again.
    pub fn reset_clock(&mut self) {
        self.scenario_now = Arc::default();
    }

    fn reading(&self, scope: Scope, generator: &Generator) -> i64 {
        match scope {
            Scope::Scenario => *self.scenario_now.get_or_init(clock::now_ms),
            Scope::Live => clock::now_ms(),
            Scope::Run => generator.run_started(),
        }
    }

    pub fn set_redactor(&mut self, redactor: Redactor) {
        self.redactor = redactor;
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        for frame in self.frames.iter().rev() {
            if let Some(v) = frame.get(name) {
                return Some(v.as_str());
            }
        }
        self.globals.get(name).map(String::as_str)
    }

    /// Every variable a step can read, as one map: globals first, then the
    /// frames from the root up, so the nearest definition wins like `get`.
    pub fn visible(&self) -> BTreeMap<String, String> {
        self.globals
            .iter()
            .chain(self.frames.iter().flatten())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    #[expect(clippy::expect_used, reason = "the frame stack is never empty")]
    pub fn set(&mut self, name: &str, value: String) {
        self.redactor.variable(name, &value);
        self.frames
            .last_mut()
            .expect("the frame stack is never empty")
            .insert(name.to_string(), value);
    }

    pub fn mark_secret(&mut self, name: &str) {
        self.secret_names.insert(name.to_string());
    }

    pub fn is_secret(&self, name: &str) -> bool {
        self.secret_names.contains(name)
    }

    pub fn set_global(&mut self, name: &str, value: String) {
        self.redactor.variable(name, &value);
        self.globals.insert(name.to_string(), value);
    }

    /// True when `name` is already held by the ROOT frame — the file-level
    /// variables, never a macro's own pushed frame — so a global write under
    /// this name is permanently shadowed and never surfaces through `get`.
    /// A macro-local frame shadowing `name` does not count: it is gone once
    /// the macro pops, and the global write becomes visible again.
    #[expect(clippy::expect_used, reason = "the frame stack is never empty")]
    pub fn shadowed_by_frame(&self, name: &str) -> bool {
        self.frames
            .first()
            .expect("the frame stack is never empty")
            .contains_key(name)
    }

    #[cfg(test)]
    pub fn remove(&mut self, name: &str) {
        for frame in &mut self.frames {
            frame.remove(name);
        }
        self.globals.remove(name);
    }

    pub fn push_frame(&mut self) {
        self.frames.push(HashMap::new());
    }

    /// Pops the top frame, copying into the parent only what `exports` lists.
    /// Supports a glob of the form `last_insert_id_*`. Returns the exported
    /// pairs so a caller in debug mode can log them.
    pub fn pop_frame(&mut self, exports: &[String]) -> Result<Vec<(String, String)>, String> {
        // Check BEFORE popping: `Vec::pop` is irreversible, and the root frame must not be popped.
        if self.frames.len() <= 1 {
            return Err("cannot pop the root frame".into());
        }
        let top = self
            .frames
            .pop()
            .ok_or("attempted to pop a frame from an empty stack")?;
        let mut exported: Vec<(String, String)> = Vec::new();
        for pattern in exports {
            if let Some(prefix) = pattern.strip_suffix('*') {
                let matched = top.iter().filter(|(k, _)| k.starts_with(prefix));
                exported.extend(matched.map(|(k, v)| (k.clone(), v.clone())));
            } else {
                let v = top.get(pattern).ok_or_else(|| {
                    format!("macro declared export {pattern:?}, but the variable is not set")
                })?;
                exported.push((pattern.clone(), v.clone()));
            }
        }
        for (k, v) in &exported {
            self.set(k, v.clone());
        }
        Ok(exported)
    }

    pub fn all_vars(&self) -> Vec<(String, String)> {
        let mut result = Vec::new();
        for (name, value) in &self.globals {
            result.push((name.clone(), value.clone()));
        }
        for frame in &self.frames {
            for (name, value) in frame {
                result.push((name.clone(), value.clone()));
            }
        }
        result
    }
}

impl Default for VarStack {
    fn default() -> Self {
        Self::new()
    }
}

/// SQL NULL sentinel. NUL bytes never occur in `.feature` text, so the
/// value can never be confused with real data. `<<null>>` expands into it,
/// and the `db` plugin reads it back as NULL — a single point of substitution is kept.
pub const NULL_SENTINEL: &str = "\u{0}__bddkit_null__\u{0}";

/// One whole `<<name>>` or `<<function(arguments)>>` slot, with no capture
/// group. It is the single definition of what a slot is: `SLOT` below is built
/// from it, and `steps::expression` accepts it in a typed parameter, so the two
/// can never disagree about what the runner will substitute.
pub const PLACEHOLDER: &str = r"<<[^\W\d]\w*(?:\([^)]*\))?>>";

/// True when `text` is exactly one slot and nothing else.
pub fn is_whole_slot(text: &str) -> bool {
    static WHOLE: LazyLock<regex::Regex> =
        LazyLock::new(|| crate::constant::regex(&format!("^(?:{PLACEHOLDER})$")));
    WHOLE.is_match(text)
}

static SLOT: LazyLock<regex::Regex> = LazyLock::new(|| crate::constant::regex(PLACEHOLDER));

/// The check before a run of the date slots in text that will be
/// interpolated: their arguments are written in the slot, so a wrong one is
/// known without a value.
pub fn check_dates<'a>(texts: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    for slot in texts.into_iter().flat_map(|text| SLOT.find_iter(text)) {
        let inner = &slot.as_str()[2..slot.len() - 2];
        let Some((name, rest)) = inner.split_once('(') else {
            continue;
        };
        let args = &rest[..rest.len() - 1];
        if let Some(value) = clock::evaluate(name, args, |_| clock::now_ms()) {
            value?;
        }
    }
    Ok(())
}

/// Substitutes `<<…>>`. Applied ONLY to arguments, doc strings, and table
/// cells — never to the whole step text, or pre-run validation would be impossible.
pub fn interpolate(input: &str, vars: &VarStack, generator: &Generator) -> Result<String, String> {
    interpolate_with(input, vars, generator, &mut Vec::new())
}

/// `interpolate`, plus the `(expression, value)` of every slot it resolved, in
/// order of appearance. The pairs come from the same pass as the string: a
/// second pass would draw new `<<unique()>>` values the step never sent.
pub fn interpolate_with(
    input: &str,
    vars: &VarStack,
    generator: &Generator,
    resolved: &mut Vec<(String, String)>,
) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut last = 0usize;
    for m in SLOT.find_iter(input) {
        out.push_str(&input[last..m.start()]);
        // `PLACEHOLDER` has no groups, so the name and arguments are read off
        // the match: a name is `\w` only, so the first `(` opens the arguments,
        // and the slot then ends in `)>>`.
        let inner = &m.as_str()[2..m.len() - 2];
        let (name, args) = match inner.split_once('(') {
            Some((name, rest)) => (name, Some(&rest[..rest.len() - 1])),
            None => (inner, None),
        };
        let value = match (name, args) {
            ("unique", a) => generator.next(parse_kind(a.unwrap_or(""))?),
            ("uuid", _) => uuid::Uuid::now_v7().to_string(),
            ("null", None) => NULL_SENTINEL.to_string(),
            // The prefix every `<<unique()>>` token already carries, written
            // down so a suite can delete exactly what this run created.
            ("run_id", None) => generator.run_id().to_string(),
            (n, None) => vars
                .get(n)
                .ok_or_else(|| format!("variable {n:?} is not set"))?
                .to_string(),
            (n, Some(args)) => clock::evaluate(n, args, |scope| vars.reading(scope, generator))
                .unwrap_or_else(|| Err(format!("unknown function {n:?}")))?,
        };
        out.push_str(&value);
        resolved.push((inner.to_string(), value));
        last = m.end();
    }
    out.push_str(&input[last..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn visible_merges_globals_and_frames_with_the_top_frame_winning() {
        let mut s = VarStack::new();
        s.set_global("a", "global".into());
        s.set("a", "frame".into());
        s.set("b", "b".into());
        s.push_frame();
        s.set("b", "inner".into());
        let v = s.visible();
        assert_eq!(v["a"], "frame");
        assert_eq!(v["b"], "inner");
    }

    use super::*;

    #[test]
    fn reads_down_the_stack_writes_to_top() {
        let mut s = VarStack::new();
        s.set("a", "1".into());
        s.push_frame();
        assert_eq!(s.get("a"), Some("1"), "the inner frame sees the outer one");
        s.set("b", "2".into());
        s.pop_frame(&[]).unwrap();
        assert_eq!(s.get("b"), None, "an unexported variable does not survive");
    }

    #[test]
    fn inner_frame_shadows_without_clobbering() {
        let mut s = VarStack::new();
        s.set("t", "outer".into());
        s.push_frame();
        s.set("t", "inner".into());
        assert_eq!(s.get("t"), Some("inner"));
        s.pop_frame(&[]).unwrap();
        assert_eq!(
            s.get("t"),
            Some("outer"),
            "a macro must not clobber the scenario's variable"
        );
    }

    #[test]
    fn exports_named_variables() {
        let mut s = VarStack::new();
        s.push_frame();
        s.set("companyId", "42".into());
        s.set("tmp", "garbage".into());
        s.pop_frame(&["companyId".to_string()]).unwrap();
        assert_eq!(s.get("companyId"), Some("42"));
        assert_eq!(s.get("tmp"), None);
    }

    #[test]
    fn pop_frame_returns_the_exported_pairs_for_debug_logging() {
        let mut s = VarStack::new();
        s.push_frame();
        s.set("companyId", "42".into());
        s.set("tmp", "garbage".into());
        let exported = s.pop_frame(&["companyId".to_string()]).unwrap();
        assert_eq!(exported, vec![("companyId".to_string(), "42".to_string())]);
    }

    #[test]
    fn exports_glob_pattern() {
        let mut s = VarStack::new();
        s.push_frame();
        s.set("last_insert_id_users", "7".into());
        s.set("last_insert_id_companies", "8".into());
        s.set("other", "x".into());
        s.pop_frame(&["last_insert_id_*".to_string()]).unwrap();
        assert_eq!(s.get("last_insert_id_users"), Some("7"));
        assert_eq!(s.get("last_insert_id_companies"), Some("8"));
        assert_eq!(s.get("other"), None);
    }

    #[test]
    fn missing_export_fails_loudly() {
        let mut s = VarStack::new();
        s.push_frame();
        let err = s.pop_frame(&["companyId".to_string()]).unwrap_err();
        assert!(
            err.contains("companyId"),
            "the error must name the variable: {err}"
        );
    }

    #[test]
    fn globals_survive_frame_pop() {
        let mut s = VarStack::new();
        s.push_frame();
        s.set_global("token", "abc".into());
        s.pop_frame(&[]).unwrap();
        assert_eq!(s.get("token"), Some("abc"));
    }

    #[test]
    fn frame_shadows_global() {
        let mut s = VarStack::new();
        s.set_global("x", "global".into());
        s.set("x", "framed".into());
        assert_eq!(s.get("x"), Some("framed"));
    }

    #[test]
    fn shadowed_by_frame_is_true_for_a_root_frame_variable() {
        let mut s = VarStack::new();
        s.set("x", "file-level".into());
        assert!(s.shadowed_by_frame("x"));
    }

    /// A macro's own pushed frame is not "file-level": it is gone once the
    /// macro pops, and a global write made inside it becomes visible again.
    #[test]
    fn shadowed_by_frame_ignores_a_macro_local_frame() {
        let mut s = VarStack::new();
        s.push_frame();
        s.set("x", "macro-local".into());
        assert!(!s.shadowed_by_frame("x"));
    }

    #[test]
    fn pop_frame_refuses_to_remove_root_frame() {
        let mut s = VarStack::new();
        s.set("a", "1".into());
        let err = s.pop_frame(&[]).unwrap_err();
        assert!(err.contains("root"), "the error must explain why: {err}");
        // the stack must stay untouched: data is in place, set() does not panic
        assert_eq!(
            s.get("a"),
            Some("1"),
            "the root frame must not be damaged by the refusal"
        );
        s.set("b", "2".into());
        assert_eq!(
            s.get("b"),
            Some("2"),
            "the stack must stay usable after the refusal"
        );
    }

    #[test]
    fn remove_clears_frame_and_global() {
        let mut s = VarStack::new();
        s.set("frameVar", "framed".into());
        s.set_global("globalVar", "global".into());
        s.remove("frameVar");
        s.remove("globalVar");
        assert_eq!(
            s.get("frameVar"),
            None,
            "remove must clear the frame variable"
        );
        assert_eq!(
            s.get("globalVar"),
            None,
            "remove must clear the global variable"
        );
    }

    fn generator() -> Generator {
        Generator::new()
    }

    #[test]
    fn substitutes_variable() {
        let mut s = VarStack::new();
        s.set("email", "a@b.net".into());
        assert_eq!(
            interpolate("to:<<email>>!", &s, &generator()).unwrap(),
            "to:a@b.net!"
        );
    }

    #[test]
    fn substitutes_several_slots_in_one_string() {
        let mut s = VarStack::new();
        s.set("a", "1".into());
        s.set("b", "2".into());
        assert_eq!(interpolate("<<a>>-<<b>>", &s, &generator()).unwrap(), "1-2");
    }

    #[test]
    fn leaves_text_without_slots_untouched() {
        let s = VarStack::new();
        assert_eq!(
            interpolate("plain text", &s, &generator()).unwrap(),
            "plain text"
        );
    }

    #[test]
    fn unknown_variable_is_an_error_naming_it() {
        let s = VarStack::new();
        let err = interpolate("<<missing>>", &s, &generator()).unwrap_err();
        assert!(err.contains("is not set"), "{err}");
    }

    #[test]
    fn unique_calls_differ_within_one_string() {
        let s = VarStack::new();
        let out = interpolate("<<unique(token)>>|<<unique(token)>>", &s, &generator()).unwrap();
        let (a, b) = out.split_once('|').unwrap();
        assert_ne!(a, b, "each call must produce a new value");
    }

    #[test]
    fn unique_without_argument_is_token() {
        let s = VarStack::new();
        let out = interpolate("<<unique()>>", &s, &generator()).unwrap();
        assert!(out.starts_with('u'), "{out}");
    }

    #[test]
    fn unknown_unique_kind_is_rejected() {
        let s = VarStack::new();
        assert!(interpolate("<<unique(banana)>>", &s, &generator()).is_err());
    }

    #[test]
    fn uuid_function_produces_v7() {
        let s = VarStack::new();
        let out = interpolate("<<uuid()>>", &s, &generator()).unwrap();
        let parsed = uuid::Uuid::parse_str(&out).unwrap();
        assert_eq!(parsed.get_version_num(), 7);
    }

    #[test]
    fn unknown_function_is_rejected() {
        let s = VarStack::new();
        let err = interpolate("<<microtime(true)>>", &s, &generator()).unwrap_err();
        assert!(err.contains("unknown function"), "{err}");
    }

    #[test]
    fn run_id_expands_to_the_prefix_every_unique_token_carries() {
        let s = VarStack::new();
        let g = generator();
        let out = interpolate("<<run_id>>", &s, &g).unwrap();
        assert_eq!(out, g.run_id());
        assert!(
            g.next(crate::unique::UniqueKind::Token)
                .starts_with(&format!("u{out}")),
            "a LIKE on the run_id must reach every unique token of the run"
        );
    }

    #[test]
    fn null_expands_to_sentinel() {
        let s = VarStack::new();
        assert_eq!(
            interpolate("<<null>>", &s, &generator()).unwrap(),
            NULL_SENTINEL
        );
    }

    #[test]
    fn the_placeholder_is_one_whole_slot_without_capture_groups() {
        let re = crate::constant::regex(&format!("^(?:{PLACEHOLDER})$"));
        for slot in [
            "<<code>>",
            "<<unique()>>",
            "<<unique(token)>>",
            "<<run_id>>",
            "<<имя>>",
        ] {
            assert!(re.is_match(slot), "{slot}");
        }
        for text in ["<<1x>>", "<<code>>0", "<code>", "<<a b>>"] {
            assert!(!re.is_match(text), "{text}");
        }
        assert_eq!(
            re.captures_len(),
            1,
            "a capture group would shift a step's positional captures"
        );
    }

    #[test]
    fn now_is_the_scenario_reading_and_live_now_is_not() {
        let mut s = VarStack::new();
        s.scenario_now.set(86_400_000).unwrap();
        let g = generator();
        g.set_run_started(2 * 86_400_000);
        let text = "<<now(date)>> <<today()>> <<run_today()>>";
        assert_eq!(
            interpolate(text, &s.child(), &g).unwrap(),
            "1970-01-02 1970-01-02 1970-01-03"
        );
        assert_ne!(
            interpolate("<<live_today()>>", &s, &g).unwrap(),
            "1970-01-02"
        );
        s.reset_clock();
        assert_ne!(interpolate("<<today()>>", &s, &g).unwrap(), "1970-01-02");
    }

    #[test]
    fn a_reading_first_taken_in_a_child_scope_is_the_callers_too() {
        let s = VarStack::new();
        let text = interpolate("<<now(unix_ms)>>", &s.child(), &generator()).unwrap();
        assert_eq!(s.scenario_now.get().map(ToString::to_string), Some(text));
    }

    #[test]
    fn a_date_name_without_parentheses_is_a_variable() {
        let mut s = VarStack::new();
        s.set("now", "mine".into());
        assert_eq!(interpolate("<<now>>", &s, &generator()).unwrap(), "mine");
    }
}
