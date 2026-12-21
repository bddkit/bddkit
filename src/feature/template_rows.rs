//! A template file run on its own: no Outline expansion, a row of `Examples`
//! is the arguments of a synthetic call. The steps stay as written, so the
//! caller's text never reaches them and `<x>` is plain text.

use super::{ExpandedScenario, LoadedFeature, display_path, strip_at, to_step};
use crate::steps::expression::{self, Compiled};
use std::sync::Arc;

/// What a row binds before its Background runs.
#[derive(Debug, Clone)]
pub struct TemplateRow {
    pub compiled: Arc<Compiled>,
    /// `(column, cell)` as written: a cell is interpolated only when it is bound.
    pub cells: Vec<(String, String)>,
    /// The `@docstring` variable, whose value is the cell of that column.
    pub docstring: Option<String>,
    /// The `@imports` variables, whose values are the cells of those columns.
    pub imports: Vec<String>,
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
    let docstring = docstring_name(sc);
    let imports = imports_name(sc);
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
            docstring: docstring.clone(),
            imports: imports.clone(),
        }),
    };
    if sc.examples.is_empty() {
        return if compiled.params.is_empty() && docstring.is_none() && imports.is_empty() {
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

static NAME: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| crate::constant::regex(r"^[^\W\d]\w*$"));

static DOCSTRING_TAG: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| crate::constant::regex(r"^docstring\((.*)\)$"));

/// The variable a template's doc string goes into, from `@docstring(<name>)`.
/// One tag at most, and the name is a variable name.
pub fn docstring_of(lf: &LoadedFeature, sc: &gherkin::Scenario) -> Result<Option<String>, String> {
    let at = display_path(&lf.path);
    let mut found: Option<String> = None;
    for tag in &sc.tags {
        let Some(c) = DOCSTRING_TAG.captures(strip_at(tag)) else {
            continue;
        };
        let name = c[1].trim();
        if !NAME.is_match(name) {
            return Err(format!(
                "{at}:{}: @docstring({name}) needs a variable name",
                sc.position.line
            ));
        }
        if found.replace(name.to_string()).is_some() {
            return Err(format!(
                "{at}:{}: a template takes one @docstring",
                sc.position.line
            ));
        }
    }
    Ok(found)
}

/// The `@docstring` name of a scenario the catalog has already validated.
pub fn docstring_name(sc: &gherkin::Scenario) -> Option<String> {
    sc.tags
        .iter()
        .find_map(|tag| DOCSTRING_TAG.captures(strip_at(tag)))
        .map(|c| c[1].trim().to_string())
}

static IMPORTS_TAG: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| crate::constant::regex(r"^imports\((.*)\)$"));

/// The caller variables a template reads, from `@imports(a,b)`. Every tag
/// contributes; a name is a plain variable name, so an empty one and a glob
/// are refused: a glob would hide the dependency the tag is there to show.
pub fn imports_of(lf: &LoadedFeature, sc: &gherkin::Scenario) -> Result<Vec<String>, String> {
    let at = format!("{}:{}", display_path(&lf.path), sc.position.line);
    let mut out: Vec<String> = Vec::new();
    for tag in &sc.tags {
        let Some(c) = IMPORTS_TAG.captures(strip_at(tag)) else {
            continue;
        };
        for name in c[1].split(',').map(str::trim) {
            if name.is_empty() {
                return Err(format!("{at}: @imports() tag has an empty name"));
            }
            if name.contains('*') {
                return Err(format!(
                    "{at}: @imports({name}) is a glob; name each variable the template reads"
                ));
            }
            if !NAME.is_match(name) {
                return Err(format!("{at}: @imports({name}) needs a variable name"));
            }
            if !out.iter().any(|seen| seen == name) {
                out.push(name.to_string());
            }
        }
    }
    Ok(out)
}

/// The `@imports` names of a scenario the catalog has already validated.
pub fn imports_name(sc: &gherkin::Scenario) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in &sc.tags {
        let Some(c) = IMPORTS_TAG.captures(strip_at(tag)) else {
            continue;
        };
        for name in c[1].split(',').map(str::trim) {
            if !out.iter().any(|seen| seen == name) {
                out.push(name.to_string());
            }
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
        let takes = !compiled.params.is_empty()
            || docstring_name(sc).is_some()
            || !imports_name(sc).is_empty();
        (takes && sc.examples.is_empty()).then(|| {
            format!(
                "{}:{line}: the template {:?} takes parameters, a doc string or imports and has no Examples, so it cannot run on its own; it runs when a scenario calls it",
                display_path(&self.path),
                sc.name
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tag(tags: &str) -> Result<Option<String>, String> {
        let src =
            format!("Feature: f\n  {tags}\n  Scenario: s\n    Then the response code is 200\n");
        let lf = LoadedFeature::from_text(PathBuf::from("t.feature"), &src).expect("parses");
        docstring_of(&lf, &lf.feature.scenarios[0])
    }

    #[test]
    fn a_name_is_read_and_a_bad_or_repeated_one_is_refused() {
        assert_eq!(tag("@docstring(payload)"), Ok(Some("payload".into())));
        assert_eq!(tag("@smoke"), Ok(None));
        assert!(tag("@docstring(1x)").unwrap_err().contains("variable name"));
        assert!(tag("@docstring()").is_err());
        assert!(
            tag("@docstring(a) @docstring(b)")
                .unwrap_err()
                .contains("one @docstring")
        );
    }

    #[test]
    fn imports_are_read_merged_and_a_bad_name_is_refused() {
        let read = |tags: &str| {
            let src =
                format!("Feature: f\n  {tags}\n  Scenario: s\n    Then the response code is 200\n");
            let lf = LoadedFeature::from_text(PathBuf::from("t.feature"), &src).expect("parses");
            imports_of(&lf, &lf.feature.scenarios[0])
        };
        assert_eq!(
            read("@imports(a,b) @imports(b,c)"),
            Ok(vec!["a".into(), "b".into(), "c".into()])
        );
        assert_eq!(read("@smoke"), Ok(vec![]));
        assert!(
            read("@imports()")
                .unwrap_err()
                .contains("t.feature:3: @imports() tag has an empty name")
        );
        assert!(read("@imports(a,,b)").is_err());
        assert!(read("@imports(a_*)").unwrap_err().contains("glob"));
        assert!(read("@imports(1x)").unwrap_err().contains("variable name"));
    }
}
