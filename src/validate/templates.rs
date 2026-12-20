//! The check of a template call: the template is entered in the call graph and
//! every step of its Background and body is matched and checked, like the body
//! of an include. Only templates a selected scenario reaches get here.

use super::call_graph::Chain;
use super::{Problem, check_include_body_step, display_path};
use crate::feature::{LoadedFeature, TagFilter};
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

/// The rows of a template file run on its own: the `Examples` columns are
/// exactly the parameters, and a cell that is not a whole `<<…>>` slot is of
/// its parameter's type, the way a call's literal is. A whole slot is checked
/// when it is bound.
pub(super) fn check_rows(lf: &LoadedFeature, filter: &TagFilter) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut problem = |line: usize, message: String| {
        problems.push(Problem {
            file: lf.path.clone(),
            line,
            message,
        });
    };
    for sc in lf.scenarios().map(|r| r.scenario) {
        let Ok(compiled) = crate::steps::expression::compile(&sc.name, "any") else {
            continue;
        };
        if !lf.keeps_a_row(filter, sc) {
            continue;
        }
        let names: BTreeSet<&str> = compiled.params.iter().map(|p| p.name.as_str()).collect();
        for block in &sc.examples {
            let Some(header) = block.table.as_ref().and_then(|t| t.rows.first()) else {
                continue;
            };
            let columns: BTreeSet<&str> = header.iter().map(String::as_str).collect();
            let at = block.position.line;
            if columns.len() != header.len() {
                problem(at, format!("Examples of {:?} repeats a column", sc.name));
            }
            for column in columns.difference(&names) {
                problem(
                    at,
                    format!(
                        "Examples column {column:?} is not a parameter of {:?}",
                        sc.name
                    ),
                );
            }
            for name in names.difference(&columns) {
                problem(
                    at,
                    format!(
                        "Examples has no column for parameter <{name}> of {:?}",
                        sc.name
                    ),
                );
            }
        }
        for ex in lf.expand(sc) {
            let (Some(row), Some(block)) = (&ex.template, ex.examples_line) else {
                continue;
            };
            if !lf.selects_row(filter, sc, &ex) {
                continue;
            }
            for (column, cell) in &row.cells {
                let param = compiled.params.iter().find(|p| p.name == *column);
                if let Some(Err(error)) = param
                    .filter(|_| !crate::vars::is_whole_slot(cell))
                    .map(|p| p.check(cell))
                {
                    problem(ex.row_line.unwrap_or(block), error);
                }
            }
        }
    }
    problems
}
