//! The static check of the template names, run while the registry is built: no
//! template may be matched by a builtin step, a plugin step declared as an
//! expression, a macro or another template. A plugin step declared with a
//! `pattern` has no token model, so its overlap shows as an ambiguity on the
//! calling line (`Registry::find`), still before the first request.

use super::{BUILTIN_STEPS, COMPILED_BUILTINS, Registry, StepId, StepTarget, expression};
use crate::templates::TemplateCatalog;
use crate::validate::call_graph::{Chain, Node, is_include};

impl Registry {
    pub(super) fn check_template_conflicts(
        &self,
        plugin_expressions: &[&expression::Compiled],
    ) -> Result<(), String> {
        let definitions = &self.templates.definitions;
        for (index, left) in definitions.iter().enumerate() {
            let site = TemplateCatalog::site(left);
            let clash = |what: String| {
                Err(format!(
                    "template {:?} from {site} conflicts with {what}",
                    left.step
                ))
            };
            for (def, builtin) in BUILTIN_STEPS.iter().zip(COMPILED_BUILTINS.iter()) {
                if expression::conflicts(&left.compiled.variants, &builtin.variants) {
                    return clash(format!("builtin step {:?}", def.expression));
                }
            }
            for plugin in plugin_expressions {
                if expression::conflicts(&left.compiled.variants, &plugin.variants) {
                    return clash(format!("plugin step {:?}", plugin.template));
                }
            }
            for definition in &self.macros {
                if expression::conflicts(&left.compiled.variants, &definition.compiled.variants) {
                    return clash(format!(
                        "macro step {:?} from {}:{}",
                        definition.step,
                        definition.source.display(),
                        definition.line
                    ));
                }
            }
            for right in definitions.iter().skip(index + 1) {
                if expression::conflicts(&left.compiled.variants, &right.compiled.variants) {
                    return clash(format!(
                        "template {:?} from {}",
                        right.step,
                        TemplateCatalog::site(right)
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Registry {
    /// What a call may carry besides its text, decided on the raw step: a macro
    /// takes neither a doc string nor a table; a template takes a doc string
    /// exactly when it declares `@docstring`, and never a table. Any other
    /// target passes.
    pub(crate) fn refuse_attached(
        &self,
        target: &StepTarget,
        docstring: bool,
        table: bool,
    ) -> Result<(), String> {
        match *target {
            StepTarget::Macro(_) if docstring => {
                Err("a macro call does not support a docstring".into())
            }
            StepTarget::Macro(_) if table => Err("a macro call does not support a table".into()),
            StepTarget::Template(_) if table => Err("a template call does not take a table".into()),
            StepTarget::Template(index) => {
                let definition = &self.templates.definitions[index];
                match (&definition.docstring, docstring) {
                    (None, true) => Err(format!(
                        "template {:?} takes no doc string; declare @docstring(<name>) on it to pass one",
                        definition.step
                    )),
                    (Some(name), false) => Err(format!(
                        "template {:?} declares @docstring({name}), so the call needs a doc string",
                        definition.step
                    )),
                    _ => Ok(()),
                }
            }
            StepTarget::Macro(_) | StepTarget::Builtin { .. } | StepTarget::Plugin { .. } => Ok(()),
        }
    }

    /// One template call in the static call graph, followed through its
    /// Background and steps for further calls only. Nothing else about the
    /// body is checked here: a template is validated when a selected scenario
    /// reaches it (`validate::check_template_call`), so a library of templates
    /// whose plugin is not loaded does not fail a suite that never calls it.
    pub(crate) fn walk_template(
        &self,
        index: usize,
        chain: &mut Chain,
        at: String,
    ) -> Result<(), String> {
        let definition = &self.templates.definitions[index];
        chain.enter(Node::Template(index), definition.step.clone(), at)?;
        let base = definition
            .file
            .parent()
            .unwrap_or(std::path::Path::new("."));
        let body = definition.body();
        for step in definition.background().iter().chain(&body.steps) {
            // An ambiguous or unknown step is reported where the template is
            // reached; the graph only follows what it can name.
            let Ok(Some((target, caps))) = self.find(&step.text) else {
                continue;
            };
            let here = format!(
                "{}:{}",
                crate::feature::display_path(&definition.file),
                step.line
            );
            match target {
                StepTarget::Macro(target) => self.walk_macro(target, chain, here)?,
                StepTarget::Template(target) => self.walk_template(target, chain, here)?,
                StepTarget::Builtin { id, .. } if is_include(id) => {
                    let scenario = (id == StepId::IncludeScenario).then(|| caps[1].as_str());
                    crate::validate::check_include_call(
                        &caps[0],
                        scenario,
                        base,
                        step.table.as_deref(),
                        self,
                        chain,
                        here,
                    )?;
                }
                StepTarget::Builtin { .. } | StepTarget::Plugin { .. } => {}
            }
        }
        chain.leave();
        Ok(())
    }
}

impl Registry {
    /// The templates a macro calls, through the macros it calls too.
    pub(crate) fn templates_called_by(&self, index: usize) -> Vec<usize> {
        let mut seen = std::collections::BTreeSet::new();
        let mut found = Vec::new();
        let mut open = vec![index];
        while let Some(macro_index) = open.pop() {
            if !seen.insert(macro_index) {
                continue;
            }
            for step in &self.macros[macro_index].body {
                match self.find(&step.text) {
                    Ok(Some((StepTarget::Template(template), _))) if !found.contains(&template) => {
                        found.push(template);
                    }
                    Ok(Some((StepTarget::Macro(next), _))) => open.push(next),
                    _ => {}
                }
            }
        }
        found
    }
}
