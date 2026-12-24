pub mod debug;
pub mod expression;
pub mod help;
mod kind;
mod macro_check;
pub mod plugin;
mod suggest;
mod template_check;
pub mod vars;

pub use kind::{OptionsSource, StepDef, StepKind};

use crate::failure::StepError;
use crate::macros::{MacroCatalog, MacroDef};
use crate::options::{OptionsLayer, PollingOptionsLayer};
use crate::polling::PollMode;
use crate::polling::{AttemptError, AttemptResult};
use crate::templates::{TemplateCatalog, TemplateDef};
use crate::world::World;
use kind::{action, assertion, negative_assertion, utility};
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepId {
    UsePluginInstance,
    ExpectEventually,
    ExpectWithin,
    ExpectWithinEvery,
    ExpectHold,
    ExpectHoldEvery,
    // variables
    SetVariable,
    SetVariableGlobal,
    VariableEquals,
    VariableNotEquals,
    VariableContains,
    VariableNotContains,
    VariableMatches,
    VariableNotMatches,
    VariableEmpty,
    VariableContainsJson,
    VariableEqualsJson,
    VariableNotContainsJson,
    VariableNodeCount,
    VariableNodeCountAtLeast,
    VariableNodeCountAtMost,
    ExtractJsonFromVariable,
    ExtractJsonFromVariableGlobal,
    ExtractRegexFromVariable,
    ExtractRegexFromVariableGlobal,
    EncryptWithAes,
    // debug
    DebugOn,
    DebugOff,
    EvidenceOn,
    EvidenceOff,
    Sleep,
    ShowAllVariables,
    ShowVariable,
    PrintTable,
    // include
    Include,
    IncludeScenario,
}

/// Every expression is compiled by `expression::compile` at startup; an
/// optional part may not hold a parameter, which is why each `I include` step
/// is declared twice, without and with `with prefix "{prefix}"`.
pub const BUILTIN_STEPS: &[StepDef] = &[
    utility(
        StepId::ExpectEventually,
        "general",
        "I expect the next assertion to pass eventually",
        "lets the next assertion retry with the configured polling options",
    ),
    utility(
        StepId::ExpectWithinEvery,
        "general",
        r"I expect the next assertion to pass within {seconds:uint} seconds, checking every {milliseconds:uint} milliseconds",
        "lets the next assertion retry for this long, at this interval",
    ),
    utility(
        StepId::ExpectWithin,
        "general",
        r"I expect the next assertion to pass within {seconds:uint} seconds",
        "lets the next assertion retry for this long, at the configured interval",
    ),
    utility(
        StepId::ExpectHoldEvery,
        "general",
        r"I expect the next assertion to hold for {seconds:uint} seconds, checking every {milliseconds:uint} milliseconds",
        "makes the next assertion pass only if it holds for this long, checked at this interval",
    ),
    utility(
        StepId::ExpectHold,
        "general",
        r"I expect the next assertion to hold for {seconds:uint} seconds",
        "makes the next assertion pass only if it holds for this long, checked at the configured interval",
    ),
    utility(
        StepId::SetVariableGlobal,
        "vars",
        r#"set variable "{name}" to "{value}" global"#,
        "sets a variable every scenario of this feature file can read",
    ),
    utility(
        StepId::SetVariable,
        "vars",
        r#"set variable "{name}" to "{value}""#,
        "sets a variable for the whole feature file",
    ),
    negative_assertion(
        StepId::VariableNotEquals,
        "vars",
        r#"variable "{name}" should not be equal to "{value}""#,
        "asserts a variable differs from this value",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableEquals,
        "vars",
        r#"variable "{name}" should be equal to "{value}""#,
        "asserts a variable holds exactly this value",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableContains,
        "vars",
        r#"variable "{name}" should contain "{text}""#,
        "asserts a variable's text contains this substring",
        OptionsSource::Global,
    ),
    negative_assertion(
        StepId::VariableNotContains,
        "vars",
        r#"variable "{name}" should not contain "{text}""#,
        "asserts a variable's text does not contain this substring",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableMatches,
        "vars",
        r#"variable "{name}" should match "{pattern}""#,
        "asserts a variable's text matches this regular expression, unanchored",
        OptionsSource::Global,
    ),
    negative_assertion(
        StepId::VariableNotMatches,
        "vars",
        r#"variable "{name}" should not match "{pattern}""#,
        "asserts a variable's text does not match this regular expression",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableEmpty,
        "vars",
        r#"variable "{name}" should be empty"#,
        "asserts a variable's text is empty or whitespace only",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableContainsJson,
        "vars",
        r#"variable "{name}" should contain JSON:"#,
        "asserts a variable's text is JSON containing this JSON — same matching as `the response body contains JSON`",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableEqualsJson,
        "vars",
        r#"variable "{name}" should equal JSON:"#,
        "asserts a variable's text is JSON exactly equal to this JSON",
        OptionsSource::Global,
    ),
    negative_assertion(
        StepId::VariableNotContainsJson,
        "vars",
        r#"variable "{name}" should not contain JSON:"#,
        "asserts a variable's text is JSON that does not contain this JSON",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableNodeCount,
        "vars",
        r#"the JSON node "{path}" of variable "{name}" should have {count:uint} elements"#,
        "asserts a JSON path of a variable's text selects this many elements: an array's length, or a filter's matches",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableNodeCountAtLeast,
        "vars",
        r#"the JSON node "{path}" of variable "{name}" should have at least {count:uint} elements"#,
        "asserts a JSON path of a variable's text selects at least this many elements",
        OptionsSource::Global,
    ),
    assertion(
        StepId::VariableNodeCountAtMost,
        "vars",
        r#"the JSON node "{path}" of variable "{name}" should have at most {count:uint} elements"#,
        "asserts a JSON path of a variable's text selects at most this many elements",
        OptionsSource::Global,
    ),
    utility(
        StepId::ExtractJsonFromVariableGlobal,
        "vars",
        r#"extract "{path}" from variable "{variable}" as JSON as "{name}" global"#,
        "reads a JSON path of a variable's text into a variable the whole file can see",
    ),
    utility(
        StepId::ExtractJsonFromVariable,
        "vars",
        r#"extract "{path}" from variable "{variable}" as JSON as "{name}""#,
        "reads a JSON path of a variable's text into a variable",
    ),
    utility(
        StepId::ExtractRegexFromVariableGlobal,
        "vars",
        r#"extract "{pattern}" from variable "{variable}" as "{name}" global"#,
        "reads the first capture group of a regex over a variable's text into a variable the whole file can see",
    ),
    utility(
        StepId::ExtractRegexFromVariable,
        "vars",
        r#"extract "{pattern}" from variable "{variable}" as "{name}""#,
        "reads the first capture group of a regex over a variable's text into a variable",
    ),
    utility(
        StepId::EncryptWithAes,
        "vars",
        r#"I encrypt "{value}" with AES using key "{key:secret}" as "{name}""#,
        "encrypts a value with an AES key and stores the result in a variable",
    ),
    utility(
        StepId::DebugOn,
        "debug",
        "I am in debug mode",
        "prints the generated SQL, its binds and plugin exchanges to stderr",
    ),
    utility(
        StepId::DebugOff,
        "debug",
        "I am not in debug mode",
        "stops the debug output turned on earlier in the scenario",
    ),
    utility(
        StepId::EvidenceOn,
        "debug",
        "I am collecting evidence",
        "marks the steps that follow, until the scenario ends, for --evidence=marked",
    ),
    utility(
        StepId::EvidenceOff,
        "debug",
        "I am not collecting evidence",
        "ends the mark set earlier in the scenario",
    ),
    utility(
        StepId::Sleep,
        "general",
        r"I sleep {seconds:uint} seconds",
        "pauses the scenario — a last resort, an eventual assertion is usually what you want",
    ),
    utility(
        StepId::ShowAllVariables,
        "debug",
        "Show all variables",
        "prints every variable in scope to stderr",
    ),
    utility(
        StepId::ShowVariable,
        "debug",
        r#"Show "{name}" variable"#,
        "prints one variable to stderr, failing if it is not set",
    ),
    utility(
        StepId::PrintTable,
        "debug",
        "Print table:",
        "prints the table below to stderr with variables filled in and columns aligned",
    ),
    action(
        StepId::Include,
        "general",
        r#"I include "{file}"( with:)"#,
        "Runs the only scenario of another feature file inline, sharing HTTP/DB/plugin state.",
    ),
    action(
        StepId::Include,
        "general",
        r#"I include "{file}" with prefix "{prefix}"( with:)"#,
        "Runs the only scenario of another feature file inline, sharing HTTP/DB/plugin state.",
    ),
    action(
        StepId::IncludeScenario,
        "general",
        r#"I include "{file}" scenario "{name}"( with:)"#,
        "Runs one named scenario of another feature file inline, sharing HTTP/DB/plugin state.",
    ),
    action(
        StepId::IncludeScenario,
        "general",
        r#"I include "{file}" scenario "{name}" with prefix "{prefix}"( with:)"#,
        "Runs one named scenario of another feature file inline, sharing HTTP/DB/plugin state.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepTarget {
    Builtin {
        id: StepId,
        kind: StepKind,
    },
    Macro(usize),
    /// A scenario of a template file, called by its name.
    Template(usize),
    /// A step served over FFI. It never becomes a `StepId`, which is what
    /// keeps `dispatch`'s exhaustive match (invariant 4) meaningful.
    Plugin {
        lib: usize,
        step: usize,
        kind: StepKind,
        /// The spec's `utility`; see `StepTarget::is_utility`.
        utility: bool,
    },
}

impl PartialEq<StepId> for StepTarget {
    fn eq(&self, other: &StepId) -> bool {
        matches!(self, Self::Builtin { id, .. } if id == other)
    }
}

/// The group a builtin step is declared under, for telemetry's `usage`.
pub fn group_of(id: StepId) -> &'static str {
    BUILTIN_STEPS
        .iter()
        .find(|def| def.id == id)
        .map_or(crate::telemetry::OTHER, |def| def.group)
}

/// `BUILTIN_STEPS`, compiled once and index-aligned with it. The builtins are
/// constants, so a failure here is a bug in the table, pinned by
/// `all_builtin_expressions_compile`.
#[expect(
    clippy::panic,
    reason = "compiled-in data: a malformed built-in step is a build defect every run meets first"
)]
pub static COMPILED_BUILTINS: std::sync::LazyLock<Vec<expression::Compiled>> =
    std::sync::LazyLock::new(|| {
        BUILTIN_STEPS
            .iter()
            .map(|def| {
                expression::compile(def.expression, "text")
                    .unwrap_or_else(|e| panic!("builtin step {:?}: {e}", def.expression))
            })
            .collect()
    });

/// A matched step: its target, one argument per parameter (a plugin's trailing
/// groups as they are) and the entry's parameter types.
pub type Found<'a> = (StepTarget, Vec<String>, &'a [expression::Param]);

#[derive(Debug)]
struct Entry {
    target: StepTarget,
    regex: Regex,
    /// One per parameter of an entry declared as an expression (a bare
    /// `optional` one owns two capture groups, see `Param::groups`). A
    /// group-switch regex has none; a plugin's has them only up to its last
    /// secret group (`expression::plugin_params`). Captures of either are
    /// never type-checked; a plugin's `expression` is an expression like any
    /// other.
    params: Vec<expression::Param>,
    /// What `steps list` prints for this entry.
    template: String,
    /// `expression::Compiled::loose`; `None` for a plugin's or a group-switch
    /// regex.
    loose: Option<Regex>,
}

impl Entry {
    fn compiled(target: StepTarget, compiled: &expression::Compiled) -> Self {
        Self {
            target,
            regex: compiled.regex.clone(),
            params: compiled.params.clone(),
            template: compiled.template.clone(),
            loose: compiled.loose.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Registry {
    entries: Vec<Entry>,
    macros: Vec<MacroDef>,
    templates: TemplateCatalog,
    plugins: Option<std::sync::Arc<crate::plugin::Plugins>>,
}

impl Registry {
    pub fn plugins(&self) -> Option<&std::sync::Arc<crate::plugin::Plugins>> {
        self.plugins.as_ref()
    }

    pub fn plugin_step(&self, lib: usize, step: usize) -> Option<&crate::plugin::abi::StepSpec> {
        self.plugins.as_ref()?.step_spec(lib, step)
    }

    /// The step's doc string reaches its plugin as written: no slot in it is
    /// ever replaced.
    pub fn takes_raw_docstring(&self, target: &StepTarget) -> bool {
        matches!(*target, StepTarget::Plugin { lib, step, .. }
            if self.plugin_step(lib, step).is_some_and(|spec| spec.raw_docstring))
    }

    #[cfg(test)]
    pub fn new() -> Result<Self, String> {
        Self::with_macros(MacroCatalog::default())
    }

    /// Only tests build a registry without plugins now: `main` always goes
    /// through `with_macros_and_plugins`, which is a superset.
    #[cfg(test)]
    pub fn with_macros(catalog: MacroCatalog) -> Result<Self, String> {
        Self::with_macros_and_plugins(catalog, &[], &[], None)
    }

    /// Everything is registered before macros are validated, so a macro body may
    /// name a plugin step. Order inside `entries` is irrelevant — `find` collects
    /// every match and reports ambiguity — but a plugin pattern that is not in the
    /// registry yet is indistinguishable from a typo. `plugins` is the handle a
    /// plugin step's spec is asked through at resolve, dispatch and validation
    /// time, macro bodies included.
    #[cfg(test)]
    pub fn with_macros_and_plugins(
        catalog: MacroCatalog,
        plugin_steps: &[(usize, usize, crate::plugin::Declared, StepKind, bool)],
        plugin_groups: &[String],
        plugins: Option<std::sync::Arc<crate::plugin::Plugins>>,
    ) -> Result<Self, String> {
        Self::with_catalogs(
            catalog,
            TemplateCatalog::default(),
            plugin_steps,
            plugin_groups,
            plugins,
        )
    }

    /// `with_macros_and_plugins` and the step templates, which are registered
    /// before the macros are validated so a macro body may call one.
    pub fn with_catalogs(
        catalog: MacroCatalog,
        templates: TemplateCatalog,
        plugin_steps: &[(usize, usize, crate::plugin::Declared, StepKind, bool)],
        plugin_groups: &[String],
        plugins: Option<std::sync::Arc<crate::plugin::Plugins>>,
    ) -> Result<Self, String> {
        let mut entries = Vec::with_capacity(BUILTIN_STEPS.len());
        for (def, compiled) in BUILTIN_STEPS.iter().zip(COMPILED_BUILTINS.iter()) {
            let target = StepTarget::Builtin {
                id: def.id,
                kind: def.kind,
            };
            entries.push(Entry::compiled(target, compiled));
        }
        for (index, definition) in catalog.definitions.iter().enumerate() {
            entries.push(Entry::compiled(
                StepTarget::Macro(index),
                &definition.compiled,
            ));
        }
        for (index, definition) in templates.definitions.iter().enumerate() {
            entries.push(Entry::compiled(
                StepTarget::Template(index),
                &definition.compiled,
            ));
        }
        let mut registry = Self {
            entries,
            macros: catalog.definitions,
            templates,
            plugins,
        };
        let mut expressions = Vec::new();
        for (lib, step, declared, kind, utility) in plugin_steps {
            match declared {
                crate::plugin::Declared::Pattern {
                    text,
                    secret_groups,
                } => registry.add_plugin_step(*lib, *step, text, *kind, *utility, secret_groups)?,
                crate::plugin::Declared::Expression(compiled) => {
                    let target = StepTarget::Plugin {
                        lib: *lib,
                        step: *step,
                        kind: *kind,
                        utility: *utility,
                    };
                    registry.entries.push(Entry::compiled(target, compiled));
                    expressions.push(compiled);
                }
            }
        }
        // A deprecated word switches exactly as the group it names does.
        let mut words = plugin_groups.to_vec();
        if let Some(plugins) = &registry.plugins {
            words.extend(plugins.deprecated_words().map(str::to_string));
        }
        registry.add_use_group_step(&words)?;
        registry.check_plugin_conflicts(&expressions)?;
        registry.check_template_conflicts(&expressions)?;
        registry.validate_macros()?;
        Ok(registry)
    }

    /// A registry that knows only the calls (`I include`, macros, templates):
    /// no plugin, no conflict check, no body check. It answers "what does this
    /// step call" for `@requires` inheritance in `list`, which loads no plugin.
    pub fn for_calls(catalog: MacroCatalog, templates: TemplateCatalog) -> Self {
        let includes = BUILTIN_STEPS
            .iter()
            .zip(COMPILED_BUILTINS.iter())
            .filter(|(def, _)| crate::validate::call_graph::is_include(def.id))
            .map(|(def, compiled)| {
                let target = StepTarget::Builtin {
                    id: def.id,
                    kind: def.kind,
                };
                Entry::compiled(target, compiled)
            });
        let macros = catalog
            .definitions
            .iter()
            .enumerate()
            .map(|(index, d)| Entry::compiled(StepTarget::Macro(index), &d.compiled));
        let named = templates
            .definitions
            .iter()
            .enumerate()
            .map(|(index, d)| Entry::compiled(StepTarget::Template(index), &d.compiled));
        Self {
            entries: includes.chain(macros).chain(named).collect(),
            macros: catalog.definitions,
            templates,
            plugins: None,
        }
    }

    /// Returns `Ok(None)` if the step is unknown, and `Err` if it is ambiguous.
    /// Ambiguity is an error, not "first wins": a silently shadowed step
    /// is more expensive to debug than a failed start.
    pub fn find(&self, text: &str) -> Result<Option<(StepTarget, Vec<String>)>, String> {
        Ok(self
            .find_with_params(text)?
            .map(|(target, caps, _)| (target, caps)))
    }

    /// `find`, plus the matched entry's parameter types in declaration order —
    /// what the runner checks interpolated values against.
    pub fn find_with_params(&self, text: &str) -> Result<Option<Found<'_>>, String> {
        let mut hits = Vec::new();
        for entry in &self.entries {
            if let Some(c) = entry.regex.captures(text) {
                let caps = expression::arguments(&entry.params, &c);
                if entry
                    .params
                    .iter()
                    .zip(&caps)
                    .any(|(p, v)| !p.slot_is_whole(v))
                {
                    continue;
                }
                hits.push((entry.target, caps, entry.params.as_slice()));
            }
        }
        match hits.len() {
            0 => Ok(None),
            1 => Ok(Some(hits.remove(0))),
            _ => Err({
                for (_, caps, params) in &hits {
                    record_literal_secrets(params, caps);
                }
                format!(
                    "step {text:?} matches several definitions: {:?}",
                    hits.iter().map(|(target, _, _)| target).collect::<Vec<_>>()
                )
            }),
        }
    }

    /// What follows `unknown step: "…"` wherever that is reported (`validate`,
    /// an include body, a macro body): `\n  <line>` or nothing. A typed
    /// parameter that refused a literal is named first, in the run-time
    /// wording; otherwise the closest templates, as `steps list` prints them.
    pub fn unknown_step_detail(&self, text: &str) -> String {
        let refused = self.entries.iter().find_map(|entry| {
            let caps = entry.loose.as_ref()?.captures(text)?;
            let values = expression::arguments(&entry.params, &caps);
            record_literal_secrets(&entry.params, &values);
            entry
                .params
                .iter()
                .zip(values)
                .filter(|(_, value)| !crate::vars::is_whole_slot(value))
                .find_map(|(param, value)| param.check(&value).err())
        });
        let line = refused.or_else(|| {
            let found = suggest::closest(text, self.entries.iter().map(|e| e.template.as_str()));
            (!found.is_empty()).then(|| format!("did you mean: {}", found.join(" or ")))
        });
        line.map(|line| format!("\n  {line}")).unwrap_or_default()
    }

    /// The step text as a report, the console and the stream show it: a literal
    /// value of a `secret` parameter is written `***`, a value that came through
    /// a `<<…>>` slot stays as written. A text that matches no single entry is
    /// returned as it is — the run reports that failure itself.
    pub fn display_text<'t>(
        &self,
        text: &'t str,
        redactor: &crate::privacy::Redactor,
    ) -> std::borrow::Cow<'t, str> {
        if !redactor.enabled() {
            return std::borrow::Cow::Borrowed(text);
        }
        let mut matches = self.entries.iter().filter_map(|entry| {
            let captures = entry.regex.captures(text)?;
            Some((entry, captures))
        });
        let (Some((entry, captures)), None) = (matches.next(), matches.next()) else {
            return std::borrow::Cow::Borrowed(text);
        };
        let mut spans: Vec<(usize, usize)> = entry
            .params
            .iter()
            .filter(|param| param.ty.secret)
            .filter_map(|param| param.span(&captures))
            .filter(|capture| !crate::vars::is_whole_slot(capture.as_str()))
            .map(|capture| (capture.start(), capture.end()))
            .collect();
        if spans.is_empty() {
            return std::borrow::Cow::Borrowed(text);
        }
        // A plugin's regex can nest its groups, which a builtin's flat
        // `{name:secret}` never does: merge overlaps into one `***`.
        spans.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
        for (start, end) in spans {
            match merged.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        let mut shown = String::with_capacity(text.len());
        let mut copied = 0;
        for (start, end) in merged {
            shown.push_str(&text[copied..start]);
            shown.push_str(crate::privacy::MASK);
            copied = end;
        }
        shown.push_str(&text[copied..]);
        std::borrow::Cow::Owned(shown)
    }

    /// The macro definitions, with their bodies, in declaration order.
    pub fn macros(&self) -> &[MacroDef] {
        &self.macros
    }

    /// `(word, name, replacement group)` when `text` is `I use "<name>" <word>`
    /// with a plugin's deprecated word, for `doctor`'s hint. `run` never asks.
    pub fn deprecated_switch(&self, text: &str) -> Option<(String, String, String)> {
        let Ok(Some((
            StepTarget::Builtin {
                id: StepId::UsePluginInstance,
                ..
            },
            caps,
        ))) = self.find(text)
        else {
            return None;
        };
        let group = self.plugins.as_ref()?.resolve_group(&caps[1]).to_string();
        (group != caps[1]).then(|| (caps[1].clone(), caps[0].clone(), group))
    }

    pub fn macro_def(&self, index: usize) -> &MacroDef {
        &self.macros[index]
    }

    pub fn template_def(&self, index: usize) -> &TemplateDef {
        &self.templates.definitions[index]
    }

    /// The step templates, in the order of their files and lines.
    pub fn templates(&self) -> &TemplateCatalog {
        &self.templates
    }

    /// Registers one pattern a plugin declared. Called at startup, before the
    /// first request, so `validate::check` still sees every step (invariant 1).
    ///
    /// ponytail: no static overlap analysis between two arbitrary plugin
    /// regexes — `find` reports ambiguity per step and `validate::check` runs
    /// it over every selected step, which catches every collision that can
    /// actually fire. Upgrade path if a startup-time check is ever wanted:
    /// extend the token model in steps/expression.rs to raw regexes.
    pub fn add_plugin_step(
        &mut self,
        lib: usize,
        step: usize,
        pattern: &str,
        kind: StepKind,
        utility: bool,
        secret_groups: &[usize],
    ) -> Result<(), String> {
        let re = Regex::new(pattern)
            .map_err(|e| format!("invalid plugin step pattern {pattern:?}: {e}"))?;
        self.entries.push(Entry {
            target: StepTarget::Plugin {
                lib,
                step,
                kind,
                utility,
            },
            template: help::template(pattern),
            regex: re,
            params: expression::plugin_params(secret_groups),
            loose: None,
        });
        Ok(())
    }

    /// Registers `I use "<name>" <group>` over the groups the loaded plugins
    /// actually claim. The alternation is built from the real group names, so
    /// a group no plugin claims has no switch step and its `I use` is an
    /// unknown step before the first request.
    pub fn add_use_group_step(&mut self, groups: &[String]) -> Result<(), String> {
        if groups.is_empty() {
            return Ok(());
        }
        let alternation = groups
            .iter()
            .map(|g| regex::escape(g))
            .collect::<Vec<_>>()
            .join("|");
        let pattern = format!(r#"^I use "(?P<name>[^"]*)" (?P<group>{alternation})$"#);
        let re = Regex::new(&pattern)
            .map_err(|e| format!("invalid group-switch pattern {pattern:?}: {e}"))?;
        self.entries.push(Entry {
            target: StepTarget::Builtin {
                id: StepId::UsePluginInstance,
                kind: StepKind::Action,
            },
            template: help::template(&pattern),
            regex: re,
            params: Vec::new(),
            loose: None,
        });
        Ok(())
    }

    /// A plugin's expression meets the check a macro does. A `pattern` is an
    /// arbitrary regex with no token model, so `find` reports its overlaps.
    fn check_plugin_conflicts(&self, expressions: &[&expression::Compiled]) -> Result<(), String> {
        for (index, left) in expressions.iter().enumerate() {
            for (def, builtin) in BUILTIN_STEPS.iter().zip(COMPILED_BUILTINS.iter()) {
                if expression::conflicts(&left.variants, &builtin.variants) {
                    return Err(format!(
                        "plugin step {:?} conflicts with builtin step {:?}",
                        left.template, def.expression
                    ));
                }
            }
            for definition in &self.macros {
                if expression::conflicts(&definition.compiled.variants, &left.variants) {
                    return Err(format!(
                        "macro step {:?} from {}:{} conflicts with plugin step {:?}",
                        definition.step,
                        definition.source.display(),
                        definition.line,
                        left.template
                    ));
                }
            }
            for right in expressions.iter().skip(index + 1) {
                if expression::conflicts(&left.variants, &right.variants) {
                    return Err(format!(
                        "plugin step {:?} conflicts with plugin step {:?}",
                        left.template, right.template
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A message about to quote a step that no single entry matched cannot hide a
/// secret by position, as `Registry::display_text` does, so the literal goes to
/// the process sink, which every such message passes through.
// ponytail: masked by value, so `privacy.min_length` applies and a shorter
// secret prints; carry the spans into the message if that ever matters.
fn record_literal_secrets(params: &[expression::Param], values: &[String]) {
    for (_, value) in params
        .iter()
        .zip(values)
        .filter(|(param, value)| param.ty.secret && !crate::vars::is_whole_slot(value))
    {
        crate::privacy::record_value(value);
    }
}

/// Step arguments after interpolation.
pub struct Args {
    pub caps: Vec<String>,
    pub docstring: Option<String>,
    pub table: Option<Vec<Vec<String>>>,
}

impl Args {
    pub(crate) fn cap(&self, i: usize) -> &str {
        self.caps.get(i).map_or("", String::as_str)
    }
}

/// Arms the next assertion with a period, and an interval when one is given.
fn arm(
    w: &mut World,
    mode: PollMode,
    seconds: &str,
    milliseconds: Option<&str>,
) -> Result<(), StepError> {
    let timeout_secs = parse_positive(seconds).map_err(StepError::input)?;
    let interval_ms = milliseconds
        .map(parse_positive)
        .transpose()
        .map_err(StepError::input)?;
    if interval_ms.is_some_and(|ms| ms > timeout_secs.saturating_mul(1000)) {
        return Err(StepError::input(
            "polling interval_ms must not exceed timeout_secs",
        ));
    }
    w.arm_options(
        mode,
        OptionsLayer {
            polling: Some(PollingOptionsLayer {
                timeout_secs: Some(timeout_secs),
                interval_ms,
            }),
        },
    );
    Ok(())
}

/// One `match` instead of boxed futures and trait objects.
pub async fn dispatch(w: &mut World, id: StepId, a: &Args) -> AttemptResult {
    use vars::Count;
    let result: Result<(), StepError> = match id {
        StepId::ExpectEventually => {
            w.arm_options(PollMode::Within, OptionsLayer::default());
            Ok(())
        }
        StepId::ExpectWithin => arm(w, PollMode::Within, a.cap(0), None),
        StepId::ExpectWithinEvery => arm(w, PollMode::Within, a.cap(0), Some(a.cap(1))),
        StepId::ExpectHold => arm(w, PollMode::Hold, a.cap(0), None),
        StepId::ExpectHoldEvery => arm(w, PollMode::Hold, a.cap(0), Some(a.cap(1))),
        StepId::SetVariable => vars::set_variable(w, a.cap(0), a.cap(1), false),
        StepId::SetVariableGlobal => vars::set_variable(w, a.cap(0), a.cap(1), true),
        StepId::VariableEquals => {
            return vars::variable_equals(w, a.cap(0), a.cap(1), false);
        }
        StepId::VariableNotEquals => {
            return vars::variable_equals(w, a.cap(0), a.cap(1), true);
        }
        StepId::VariableContains => return vars::variable_contains(w, a.cap(0), a.cap(1), false),
        StepId::VariableNotContains => return vars::variable_contains(w, a.cap(0), a.cap(1), true),
        StepId::VariableMatches => return vars::variable_matches(w, a.cap(0), a.cap(1), false),
        StepId::VariableNotMatches => return vars::variable_matches(w, a.cap(0), a.cap(1), true),
        StepId::VariableEmpty => return vars::variable_empty(w, a.cap(0)),
        StepId::VariableContainsJson => {
            return vars::variable_contains_json(w, a.cap(0), a.docstring.as_ref());
        }
        StepId::VariableEqualsJson => {
            return vars::variable_equals_json(w, a.cap(0), a.docstring.as_ref());
        }
        StepId::VariableNotContainsJson => {
            return vars::variable_not_contains_json(w, a.cap(0), a.docstring.as_ref());
        }
        StepId::VariableNodeCount => {
            return vars::variable_node_count(w, a.cap(0), a.cap(1), a.cap(2), Count::Exactly);
        }
        StepId::VariableNodeCountAtLeast => {
            return vars::variable_node_count(w, a.cap(0), a.cap(1), a.cap(2), Count::AtLeast);
        }
        StepId::VariableNodeCountAtMost => {
            return vars::variable_node_count(w, a.cap(0), a.cap(1), a.cap(2), Count::AtMost);
        }
        StepId::ExtractJsonFromVariable => {
            vars::extract_json_from_variable(w, a.cap(0), a.cap(1), a.cap(2), false)
        }
        StepId::ExtractJsonFromVariableGlobal => {
            vars::extract_json_from_variable(w, a.cap(0), a.cap(1), a.cap(2), true)
        }
        StepId::ExtractRegexFromVariable => {
            vars::extract_regex_from_variable(w, a.cap(0), a.cap(1), a.cap(2), false)
        }
        StepId::ExtractRegexFromVariableGlobal => {
            vars::extract_regex_from_variable(w, a.cap(0), a.cap(1), a.cap(2), true)
        }
        StepId::EncryptWithAes => vars::encrypt_with_aes(w, a.cap(0), a.cap(1), a.cap(2)),
        StepId::UsePluginInstance => plugin::use_instance(w, a.cap(1), a.cap(0)).await,
        StepId::DebugOn => debug::debug_on(w),
        StepId::DebugOff => debug::debug_off(w),
        StepId::EvidenceOn => {
            w.trace.mark(true);
            Ok(())
        }
        StepId::EvidenceOff => {
            w.trace.mark(false);
            Ok(())
        }
        StepId::Sleep => sleep(a.cap(0)).await.map_err(StepError::input),
        StepId::ShowAllVariables => debug::show_all_variables(w).map_err(StepError::input),
        StepId::ShowVariable => debug::show_variable(w, a.cap(0)).map_err(StepError::input),
        StepId::PrintTable => debug::print_table(w, a.table.as_ref()).map_err(StepError::input),
        StepId::Include | StepId::IncludeScenario => {
            unreachable!("execute_step intercepts Include/IncludeScenario before calling dispatch")
        }
    };
    result.map_err(AttemptError::Fatal)
}

fn parse_positive(value: &str) -> Result<u64, String> {
    let parsed = value
        .parse::<u64>()
        .map_err(|_| format!("polling value must be a positive integer: {value:?}"))?;
    if parsed == 0 {
        Err("polling value must be positive".to_string())
    } else {
        Ok(parsed)
    }
}

async fn sleep(secs: &str) -> Result<(), String> {
    let n = secs
        .parse::<u64>()
        .map_err(|_| format!("not a number: {secs}"))?;
    tokio::time::sleep(std::time::Duration::from_secs(n)).await;
    Ok(())
}

#[cfg(test)]
mod tests;
