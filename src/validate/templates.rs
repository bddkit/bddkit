//! The check of a template call: the template is entered in the call graph and
//! every step of its Background and body is matched and checked, like the body
//! of an include. Only templates a selected scenario reaches get here.

use super::call_graph::Chain;
use super::{Problem, check_include_body_step, display_path};
use crate::steps::Registry;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A template checked as if a scenario called it, for `doctor`'s hint on one
/// nobody calls.
pub(crate) fn check_template_body(reg: &Registry, index: usize) -> Result<(), String> {
    let site = crate::templates::TemplateCatalog::site(reg.template_def(index));
    check_template_call(index, reg, &mut Chain::default(), site)
}

pub(super) fn check_template_call(
    index: usize,
    reg: &Registry,
    chain: &mut Chain,
    at: String,
) -> Result<(), String> {
    let definition = reg.template_def(index);
    chain.enter(
        super::call_graph::Node::Template(index),
        definition.step.clone(),
        at,
    )?;
    let base = definition
        .file
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let body = definition.body();
    for step in definition.background().iter().chain(&body.steps) {
        let here = format!("{}:{}", display_path(&definition.file), step.line);
        check_include_body_step(step, &base, reg, chain, here.clone()).map_err(|error| {
            if chain.refused() {
                error
            } else {
                format!("{here}: {error}")
            }
        })?;
    }
    chain.leave();
    Ok(())
}

/// Checks every template that was reached but whose body no check walked, and
/// whatever those reach in turn, until nothing new turns up. The check of a
/// body stops at its first bad step, so a template called after it would
/// otherwise count as called by nobody.
pub(super) fn settle(
    reg: &Registry,
    reached: &mut BTreeSet<usize>,
    validated: &mut BTreeSet<usize>,
    problems: &mut Vec<Problem>,
) {
    while let Some(index) = reached.difference(validated).next().copied() {
        let definition = reg.template_def(index);
        let site = crate::templates::TemplateCatalog::site(definition);
        let mut chain = Chain::default();
        let verdict = check_template_call(index, reg, &mut chain, site.clone());
        validated.insert(index);
        validated.extend(chain.templates());
        reached.extend(chain.templates());
        if let Err(message) = verdict {
            problems.push(Problem {
                file: definition.file.clone(),
                line: definition.line,
                message,
            });
            let mut walk = Chain::default();
            let _ = reg.walk_template(index, &mut walk, site);
            reached.extend(walk.templates());
        }
    }
}
