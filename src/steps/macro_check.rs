//! The static check of the macro catalog, run while the registry is built:
//! conflicts, every body step, and the call graph (cycles and nesting depth)
//! walked from each macro.

use super::{BUILTIN_STEPS, COMPILED_BUILTINS, Registry, StepId, StepTarget, expression};
use crate::macros::{MacroDef, MacroStep};
use crate::validate::call_graph::{Chain, Node, is_include};
use std::path::Path;

impl Registry {
    pub(super) fn validate_macros(&self) -> Result<(), String> {
        self.macro_conflicts()?;
        self.check_macro_bodies()?;
        for (index, definition) in self.macros.iter().enumerate() {
            self.walk_macro(index, &mut Chain::default(), macro_site(definition))?;
        }
        Ok(())
    }

    /// One macro call in the static call graph: opens its hop, then follows
    /// every call in its body, a macro by the registry and an `I include` by
    /// its literal path relative to the macro's own file, as the runner does.
    /// The same walk serves the registry build (each macro as a root) and an
    /// include body that calls a macro, so a cycle or a nesting over
    /// `MAX_DEPTH` through any mix of the two is found before the first request.
    pub(crate) fn walk_macro(
        &self,
        index: usize,
        chain: &mut Chain,
        at: String,
    ) -> Result<(), String> {
        let definition = &self.macros[index];
        chain.enter(Node::Macro(index), definition.step.clone(), at)?;
        if chain.known_to_fit(index) {
            chain.leave();
            return Ok(());
        }
        let outer = chain.begin();
        let here = macro_site(definition);
        for step in &definition.body {
            match self.find(&step.text)? {
                Some((StepTarget::Macro(target), _)) => {
                    self.walk_macro(target, chain, here.clone())?;
                }
                Some((StepTarget::Template(target), _)) => {
                    self.walk_template(target, chain, here.clone())?;
                }
                Some((StepTarget::Builtin { id, .. }, caps)) if is_include(id) => {
                    let scenario = (id == StepId::IncludeScenario).then(|| caps[1].as_str());
                    self.walk_macro_include(definition, &caps[0], scenario, chain)?;
                }
                _ => {}
            }
        }
        chain.finish(index, outer);
        chain.leave();
        Ok(())
    }

    /// One `I include` in a macro body, resolved against the macro's own file
    /// and written with no `with:` table.
    fn walk_macro_include(
        &self,
        definition: &MacroDef,
        path_literal: &str,
        scenario: Option<&str>,
        chain: &mut Chain,
    ) -> Result<(), String> {
        let here = macro_site(definition);
        let base = definition.source.parent().unwrap_or(Path::new("."));
        crate::validate::check_include_call(
            path_literal,
            scenario,
            base,
            None,
            self,
            chain,
            here.clone(),
        )
        .map_err(|e| {
            if chain.refused() {
                e
            } else {
                format!("{e}, in macro {:?} from {here}", definition.step)
            }
        })
    }

    /// No macro step may be matched by a builtin or by a later macro.
    fn macro_conflicts(&self) -> Result<(), String> {
        for (left_index, left) in self.macros.iter().enumerate() {
            for (def, builtin) in BUILTIN_STEPS.iter().zip(COMPILED_BUILTINS.iter()) {
                if expression::conflicts(&left.compiled.variants, &builtin.variants) {
                    return Err(format!(
                        "macro step {:?} from {}:{} conflicts with builtin step {:?}",
                        left.step,
                        left.source.display(),
                        left.line,
                        def.expression
                    ));
                }
            }
            for right in self.macros.iter().skip(left_index + 1) {
                if expression::conflicts(&left.compiled.variants, &right.compiled.variants) {
                    return Err(format!(
                        "macro step {:?} from {}:{} conflicts with {:?} from {}:{}",
                        left.step,
                        left.source.display(),
                        left.line,
                        right.step,
                        right.source.display(),
                        right.line,
                    ));
                }
            }
        }
        Ok(())
    }

    /// Checks every body step of every macro.
    fn check_macro_bodies(&self) -> Result<(), String> {
        for definition in &self.macros {
            for step in &definition.body {
                self.check_body_step(definition, step)?;
            }
        }
        Ok(())
    }

    /// The date slots of everything a matched step interpolates. A doc string
    /// its plugin takes as written is left alone.
    pub(crate) fn check_date_args(
        &self,
        target: &StepTarget,
        caps: &[String],
        docstring: Option<&str>,
        table: Option<&[Vec<String>]>,
    ) -> Result<(), String> {
        let docstring = docstring.filter(|_| !self.takes_raw_docstring(target));
        let cells = table.into_iter().flatten().flatten();
        crate::vars::check_dates(
            caps.iter()
                .map(String::as_str)
                .chain(docstring)
                .chain(cells.map(String::as_str)),
        )
    }

    /// One macro body step: known, and valid for what it calls.
    fn check_body_step(&self, definition: &MacroDef, step: &MacroStep) -> Result<(), String> {
        let at = || {
            format!(
                "{:?} from {}:{}",
                definition.step,
                definition.source.display(),
                definition.line
            )
        };
        let found = self.find(&step.text)?;
        if let Some((target, caps)) = &found
            && !matches!(target, StepTarget::Builtin { id, .. } if is_include(*id))
        {
            // A macro body step has no table.
            self.check_date_args(target, caps, step.docstring.as_deref(), None)
                .map_err(|e| format!("{e}, in macro {}", at()))?;
        }
        match found {
            Some((StepTarget::Builtin { id, .. }, _)) if is_include(id) => {
                if step.docstring.is_some() {
                    return Err(format!(
                        "I include with a doc string inside macro {} is not supported",
                        at()
                    ));
                }
                Ok(())
            }
            Some((target @ StepTarget::Plugin { .. }, caps)) => {
                crate::validate::check_plugin_step(
                    self,
                    &target,
                    &caps,
                    step.docstring.as_deref(),
                    // A macro body step has no table.
                    None,
                    definition
                        .source
                        .parent()
                        .unwrap_or(std::path::Path::new(".")),
                )
                .map_err(|e| format!("{e}, in macro {}", at()))
            }
            Some((StepTarget::Macro(_) | StepTarget::Template(_), _))
                if step.docstring.is_some() =>
            {
                Err(format!(
                    "call {:?} with a doc string inside macro {} is not supported",
                    step.text,
                    at()
                ))
            }
            Some((target @ StepTarget::Template(_), _)) => self
                .refuse_attached(&target, false, false)
                .map_err(|e| format!("{e}, in macro {}", at())),
            Some((StepTarget::Builtin { .. } | StepTarget::Macro(_), _)) => Ok(()),
            None => Err(format!(
                "unknown step {:?} in macro {}{}",
                step.text,
                at(),
                self.unknown_step_detail(&step.text),
            )),
        }
    }
}

fn macro_site(definition: &MacroDef) -> String {
    format!(
        "{}:{}",
        crate::feature::display_path(&definition.source),
        definition.line
    )
}
