//! A template file run on its own: no Outline expansion, a row of `Examples`
//! is the arguments of a synthetic call. The steps stay as written, so the
//! caller's text never reaches them and `<x>` is plain text.

use super::{ExpandedScenario, LoadedFeature, display_path, to_step};
use crate::steps::expression::{self, Compiled};
use std::sync::Arc;

/// What a row binds before its Background runs.
#[derive(Debug, Clone)]
pub struct TemplateRow {
    pub compiled: Arc<Compiled>,
    /// `(column, cell)` as written: a cell is interpolated only when it is bound.
    pub cells: Vec<(String, String)>,
}

/// The scenario name with each parameter replaced by its cell, and a `secret`
/// one by `***`: the one name a list, a report and the stream show for a row.
fn row_name(compiled: &Compiled, cells: &[(String, String)]) -> String {
    let mut name = compiled.template.clone();
    for param in &compiled.params {
        let shown = match cells.iter().find(|(column, _)| *column == param.name) {
            Some(_) if param.ty.secret => "***",
            Some((_, cell)) => cell,
            None => continue,
        };
        name = name.replace(&format!("<{}>", param.name), shown);
    }
    name
}

fn compiled(sc: &gherkin::Scenario) -> Option<Arc<Compiled>> {
    // A name that does not compile never got this far: the catalog refused it.
    expression::compile(&sc.name, "any").ok().map(Arc::new)
}

/// The rows of a template scenario: one for a template without parameters and
/// without `Examples`, one per `Examples` row, none for a template that needs
/// arguments and has no `Examples`.
pub(super) fn expand(sc: &gherkin::Scenario) -> Vec<ExpandedScenario> {
    let Some(compiled) = compiled(sc) else {
        return Vec::new();
    };
    let steps: Vec<_> = sc.steps.iter().map(to_step).collect();
    let row = |cells: Vec<(String, String)>, example, examples_line| ExpandedScenario {
        name: row_name(&compiled, &cells),
        line: sc.position.line,
        example,
        examples_line,
        row_line: None,
        steps: steps.clone(),
        substitutions: Vec::new(),
        template: Some(TemplateRow {
            compiled: Arc::clone(&compiled),
            cells,
        }),
    };
    if sc.examples.is_empty() {
        return if compiled.params.is_empty() {
            vec![row(Vec::new(), None, None)]
        } else {
            Vec::new()
        };
    }
    let mut out = Vec::new();
    for block in &sc.examples {
        let Some(table) = &block.table else { continue };
        let Some(header) = table.rows.first() else {
            continue;
        };
        for cells in table.rows.iter().skip(1) {
            let cells = header.iter().cloned().zip(cells.iter().cloned()).collect();
            out.push(row(cells, Some(out.len()), Some(block.position.line)));
        }
    }
    out
}

impl LoadedFeature {
    pub fn is_template(&self) -> bool {
        self.template
    }

    /// Why the scenario on `line` cannot be a test by itself, for a template
    /// file: it takes parameters and has no `Examples` to give them.
    pub(super) fn cannot_run_alone(&self, line: usize) -> Option<String> {
        let sc = self
            .scenarios()
            .map(|r| r.scenario)
            .find(|sc| sc.position.line == line)?;
        let compiled = compiled(sc)?;
        (!compiled.params.is_empty() && sc.examples.is_empty()).then(|| {
            format!(
                "{}:{line}: the template {:?} takes parameters and has no Examples, so it cannot run on its own; it runs when a scenario calls it",
                display_path(&self.path),
                sc.name
            )
        })
    }
}
