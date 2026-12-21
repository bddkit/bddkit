//! A call of a step template: the scenario's Background and steps run in a
//! fresh variable scope, plugin state is shared both ways, and only what the
//! scenario's `@exports` names comes back, with its secret mark.

use super::{IncludeSite, debug_exports, run_included_steps};
use crate::failure::StepError;
use crate::feature::ExpandedStep;
use crate::steps::expression::Param;
use crate::steps::{Args, Registry};
use crate::unique::Generator;
use crate::vars::VarStack;
use crate::world::World;
use std::future::Future;
use std::pin::Pin;

/// Where a template is called from: the step, the file it is written in, and
/// the nesting so far.
#[derive(Clone, Copy)]
pub(super) struct Call<'a> {
    pub(super) caller: &'a ExpandedStep,
    pub(super) source: &'a std::path::Path,
    pub(super) generator: &'a Generator,
    pub(super) depth: usize,
}

impl<'a> Call<'a> {
    pub(super) fn new(
        caller: &'a ExpandedStep,
        source: &'a std::path::Path,
        generator: &'a Generator,
        depth: usize,
    ) -> Self {
        Self {
            caller,
            source,
            generator,
            depth,
        }
    }
}

/// A parameter is a variable of the template's scope, and a `secret` one is
/// marked as such.
pub(super) fn bind_parameter(world: &mut World, param: &Param, value: String) {
    world.vars.set(&param.name, value);
    if param.ty.secret {
        world.vars.mark_secret(&param.name);
    }
}

pub(super) fn run_template<'a>(
    world: &'a mut World,
    reg: &'a Registry,
    call: Call<'a>,
    index: usize,
    args: Args,
) -> Pin<Box<dyn Future<Output = Result<(), StepError>> + Send + 'a>> {
    Box::pin(async move {
        let Call {
            caller,
            source,
            generator,
            depth,
        } = call;
        if let Some(counters) = &world.counters {
            counters.template_call();
        }
        let definition = reg.template_def(index);
        // Read in the caller's scope, before it is swapped out: a missing
        // import fails the call here, with no step of the template run.
        let imported = read_imports(world, &definition.imports, &definition.step).map_err(|e| {
            e.wrap(|message| {
                format!(
                    "{message}\n(template {})",
                    crate::templates::TemplateCatalog::site(definition)
                )
            })
        })?;
        let mut fresh = VarStack::new();
        fresh.set_redactor(world.vars.redactor());
        let saved = std::mem::replace(&mut world.vars, fresh);
        // `resolve` has checked each value against its type; a `secret`
        // parameter is marked here and registered with the redactor there.
        for (param, value) in definition.compiled.params.iter().zip(args.caps) {
            bind_parameter(world, param, value);
        }
        for (name, value, secret) in imported {
            world.vars.set(&name, value);
            if secret {
                world.vars.mark_secret(&name);
            }
        }
        // Interpolated in the caller's scope by `prepare`; `refuse_attached`
        // has matched its presence to the declaration. gherkin keeps the
        // newline after the opening and before the closing fence; the
        // variable is without them, like an `Examples` cell.
        if let (Some(name), Some(doc)) = (&definition.docstring, args.docstring) {
            let doc = doc.strip_prefix('\n').unwrap_or(&doc);
            world
                .vars
                .set(name, doc.strip_suffix('\n').unwrap_or(doc).to_string());
        }
        if world.debug {
            debug_eprintln!(
                world,
                "template {:?}",
                reg.display_text(&caller.text, &world.redactor)
            );
        }
        let expanded = definition.body();
        let background = definition.background();
        let annotations =
            crate::annotate::scenario(definition.feature(), definition.scenario(), &expanded, reg);
        let run_result = run_included_steps(
            world,
            reg,
            IncludeSite {
                caller,
                caller_source: source,
                resolved: &definition.file,
            },
            annotations.execution(background.iter().chain(expanded.steps.iter())),
            generator,
            depth,
        )
        .await;
        let exported = if run_result.is_ok() {
            let parameters: Vec<&str> = definition
                .compiled
                .params
                .iter()
                .map(|p| p.name.as_str())
                .chain(definition.docstring.as_deref())
                .chain(definition.imports.iter().map(String::as_str))
                .collect();
            exports(world, &definition.exports, &definition.step, &parameters)
        } else {
            Ok(Vec::new())
        };
        world.vars = saved;
        // Names the template whose step failed, so a failure that came
        // through a call can be traced to the definition that ran.
        run_result.map_err(|e| {
            e.wrap(|message| {
                format!(
                    "{message}\n(template {})",
                    crate::templates::TemplateCatalog::site(definition)
                )
            })
        })?;
        let exported = exported?;
        debug_exports(world, exported.iter().map(|(k, v, _)| (k, v.as_str())));
        for (name, value, secret) in exported {
            world.vars.set(&name, value);
            if secret {
                world.vars.mark_secret(&name);
            }
        }
        Ok(())
    })
}

/// What `@imports(a,b)` names, read from the caller's scope as a `<<name>>`
/// there would read it, as `(name, value, secret)`.
fn read_imports(
    world: &World,
    names: &[String],
    template: &str,
) -> Result<Vec<(String, String, bool)>, StepError> {
    names
        .iter()
        .map(|name| {
            world
                .vars
                .get(name)
                .map(|value| (name.clone(), value.to_string(), world.vars.is_secret(name)))
                .ok_or_else(|| {
                    StepError::input(format!(
                        "template {template:?}: declared import {name:?}, but the variable is not set in the caller"
                    ))
                })
        })
        .collect()
}

/// What `@exports(a,b,*)` names, as `(name, value, secret)`. A name that is
/// not set is an error; a glob takes every variable with that prefix except
/// the `parameters` and the imports (an explicit parameter name is refused when
/// the template is loaded).
pub(super) fn exports(
    world: &World,
    names: &[String],
    template: &str,
    parameters: &[&str],
) -> Result<Vec<(String, String, bool)>, StepError> {
    let mut out = Vec::new();
    for name in names {
        if let Some(prefix) = name.strip_suffix('*') {
            for (key, value) in world.vars.all_vars() {
                if key.starts_with(prefix) && !parameters.contains(&key.as_str()) {
                    let secret = world.vars.is_secret(&key);
                    out.push((key, value, secret));
                }
            }
        } else if let Some(value) = world.vars.get(name) {
            out.push((name.clone(), value.to_string(), world.vars.is_secret(name)));
        } else {
            return Err(StepError::input(format!(
                "template {template:?}: declared export {name:?}, but the variable is not set"
            )));
        }
    }
    Ok(out)
}
