//! Step templates: Gherkin scenarios whose name is a step. Every scenario of a
//! file found under the `templates` folders is one template; `Feature:` is a
//! title only. The name is a Cucumber Expression, parsed once by the parser
//! builtins and macros go through (`steps::expression`).

use crate::feature::{ExpandedScenario, ExpandedStep, LoadedFeature, ScenarioRef, to_step};
use crate::steps::expression::Compiled;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct TemplateCatalog {
    pub definitions: Vec<TemplateDef>,
    /// Entries of `templates` that name nothing on disk: not an error, `doctor`
    /// warns about each.
    pub missing: Vec<PathBuf>,
    /// The real path of every template file, so an `I include` of one is known.
    pub files: BTreeSet<PathBuf>,
}

#[derive(Debug)]
pub struct TemplateDef {
    /// The scenario name, as written.
    pub step: String,
    /// The name as a Cucumber Expression whose untyped parameters are `any`.
    pub compiled: Compiled,
    pub exports: Vec<String>,
    /// The caller's variables the template reads (`@imports`).
    pub imports: Vec<String>,
    /// The variable the caller's doc string goes into (`@docstring(<name>)`);
    /// `None` for a template that takes no doc string.
    pub docstring: Option<String>,
    pub file: PathBuf,
    /// `file` by real path, for the checks that compare files.
    real: PathBuf,
    /// The line of the `Scenario:` keyword.
    pub line: usize,
    feature: Arc<LoadedFeature>,
}

impl TemplateDef {
    /// The scenario and its `Rule:`, found again by line (a file holds one
    /// scenario per line).
    #[expect(
        clippy::expect_used,
        reason = "the definition was built from this very feature"
    )]
    pub fn scenario(&self) -> ScenarioRef<'_> {
        self.feature
            .scenarios()
            .find(|sc| sc.scenario.position.line == self.line)
            .expect("a template's scenario is in its own feature")
    }

    pub fn feature(&self) -> &LoadedFeature {
        &self.feature
    }

    /// The Background steps, then the rule's own, as a call runs them.
    pub fn background(&self) -> Vec<ExpandedStep> {
        self.feature.background_steps(self.scenario().rule)
    }

    /// The scenario as written: no Outline expansion happens in a template file.
    pub fn body(&self) -> ExpandedScenario {
        let scenario = self.scenario().scenario;
        ExpandedScenario {
            name: scenario.name.clone(),
            line: scenario.position.line,
            example: None,
            examples_line: None,
            row_line: None,
            steps: scenario.steps.iter().map(to_step).collect(),
            substitutions: Vec::new(),
            template: None,
        }
    }
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl TemplateCatalog {
    /// Walks the folders like `paths` (recursively, a file as it is), counts a
    /// file found twice once, and parses every scenario name. A file that does
    /// not parse or a name that does not compile is an error.
    pub fn load(entries: &[PathBuf]) -> Result<Self, String> {
        let mut catalog = Self::default();
        let mut present = Vec::new();
        for entry in entries {
            if entry.exists() {
                present.push(entry.clone());
            } else if !catalog.missing.contains(entry) {
                catalog.missing.push(entry.clone());
            }
        }
        let found = crate::feature::discover(&present).map_err(|error| format!("{error:#}"))?;
        let mut seen = BTreeSet::new();
        for path in found {
            if !seen.insert(real(&path)) {
                continue;
            }
            let loaded = crate::feature::load(&path).map_err(|error| format!("{error:#}"))?;
            catalog.add(&Arc::new(loaded))?;
        }
        catalog.files = seen;
        Ok(catalog)
    }

    fn add(&mut self, feature: &Arc<LoadedFeature>) -> Result<(), String> {
        crate::runner::requires::check_tags(feature)?;
        for sc in feature.scenarios() {
            let line = sc.scenario.position.line;
            let at = format!("{}:{line}", crate::feature::display_path(&feature.path));
            let compiled = crate::steps::expression::compile(&sc.scenario.name, "any")
                .map_err(|error| format!("invalid template name in {at}: {error}"))?;
            let exports = crate::feature::exports_of(feature, sc.scenario)?;
            let docstring = crate::feature::docstring_of(feature, sc.scenario)?;
            let imports = crate::feature::imports_of(feature, sc.scenario)?;
            if let Some(name) = docstring
                .as_ref()
                .filter(|name| compiled.params.iter().any(|p| p.name == **name))
            {
                return Err(format!(
                    "{at}: @docstring({name}) is also a parameter of {:?}",
                    sc.scenario.name
                ));
            }
            if let Some(name) = imports.iter().find(|name| {
                compiled.params.iter().any(|p| p.name == **name)
                    || docstring.as_ref() == Some(*name)
            }) {
                return Err(format!(
                    "{at}: @imports({name}) is a parameter or the @docstring variable of {:?}; the call binds it",
                    sc.scenario.name
                ));
            }
            // The call binds the doc string like a parameter, so it counts as one.
            if let Some(name) = exports.iter().find(|name| {
                compiled.params.iter().any(|p| p.name == **name)
                    || docstring.as_ref() == Some(*name)
            }) {
                return Err(format!(
                    "{at}: @exports({name}) names a parameter of {:?}; a template never exports its parameters",
                    sc.scenario.name
                ));
            }
            self.definitions.push(TemplateDef {
                step: sc.scenario.name.clone(),
                compiled,
                exports,
                imports,
                docstring,
                file: feature.path.clone(),
                real: real(&feature.path),
                line,
                feature: Arc::clone(feature),
            });
        }
        Ok(())
    }

    /// `file:line` of a template, for messages.
    pub fn site(definition: &TemplateDef) -> String {
        format!(
            "{}:{}",
            crate::feature::display_path(&definition.file),
            definition.line
        )
    }

    /// How to call the templates of `file`, as `Given <name> or Given <name>`,
    /// when `file` is a template file.
    pub fn calls_in(&self, file: &Path) -> Option<String> {
        let real = real(file);
        self.files.contains(&real).then(|| {
            self.definitions
                .iter()
                .filter(|definition| definition.real == real)
                .map(|definition| format!("Given {}", definition.step))
                .collect::<Vec<_>>()
                .join(" or ")
        })
    }
}

/// The real path of every file under the `templates` entries that exist, found
/// without parsing a line: `list` hides these, and a template that does not
/// parse is `run`'s to refuse.
pub fn files(entries: &[PathBuf]) -> BTreeSet<PathBuf> {
    let present: Vec<PathBuf> = entries.iter().filter(|e| e.exists()).cloned().collect();
    crate::feature::discover(&present)
        .unwrap_or_default()
        .iter()
        .map(|path| real(path))
        .collect()
}

/// The first pair of `templates` and `paths` entries where one holds the
/// other, or both are the same folder, by real path. A typed `run` argument is
/// not a `paths` entry and is never passed here.
pub fn overlap(templates: &[PathBuf], paths: &[PathBuf]) -> Option<String> {
    let lexical = |path: &Path| {
        let canonical = std::fs::canonicalize(path);
        canonical.unwrap_or_else(|_| std::path::absolute(path).unwrap_or_else(|_| path.into()))
    };
    for template in templates {
        for path in paths {
            let (inner, outer) = (lexical(template), lexical(path));
            let how = if inner == outer {
                "is the same folder"
            } else if inner.starts_with(&outer) {
                "is inside the test path"
            } else if outer.starts_with(&inner) {
                "holds the test path"
            } else {
                continue;
            };
            return Some(format!(
                "templates entry {} and paths entry {} overlap: the template folder {how}; \
                 tests and templates must not share files",
                template.display(),
                path.display()
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bddkit-templates-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_scenario_of_every_file_is_a_template_and_a_missing_folder_is_noted() {
        let root = dir("load");
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(
            root.join("a.feature"),
            "Feature: t\n  Scenario: I do one\n    Given Show all variables\n  @exports(x)\n  Scenario: I do two {n:uint}\n    Given Show all variables\n",
        )
        .unwrap();
        std::fs::write(
            root.join("nested/b.feature"),
            "Feature: u\n  Scenario: I do three\n    Given Show all variables\n",
        )
        .unwrap();
        let gone = root.join("gone");
        // The same folder twice, and a file inside it: each file counts once.
        let catalog = TemplateCatalog::load(&[
            root.clone(),
            root.join("nested"),
            root.join("a.feature"),
            gone.clone(),
        ])
        .unwrap();
        let names: Vec<&str> = catalog
            .definitions
            .iter()
            .map(|d| d.step.as_str())
            .collect();
        assert_eq!(names, ["I do one", "I do two {n:uint}", "I do three"]);
        assert_eq!(catalog.definitions[1].exports, ["x"]);
        assert_eq!(catalog.definitions[1].line, 5);
        assert_eq!(catalog.missing, [gone]);
        assert!(
            catalog
                .calls_in(&root.join("nested/../a.feature"))
                .unwrap()
                .contains("Given I do one")
        );
    }

    #[cfg(unix)]
    #[test]
    fn overlap_follows_a_symlink_to_the_same_folder() {
        let root = dir("symlink");
        let real_dir = root.join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&real_dir, &link).unwrap();
        assert!(overlap(&[link], &[real_dir]).unwrap().contains("same"));
    }

    #[test]
    fn a_broken_file_or_name_is_an_error() {
        let root = dir("broken");
        std::fs::write(
            root.join("a.feature"),
            "Feature: t\n  Scenario: I call {broken\n    Given Show all variables\n",
        )
        .unwrap();
        let error = TemplateCatalog::load(std::slice::from_ref(&root)).unwrap_err();
        assert!(error.contains("a.feature:2"), "{error}");
        std::fs::write(root.join("a.feature"), "this is not gherkin\n").unwrap();
        assert!(TemplateCatalog::load(&[root]).is_err());
    }

    #[test]
    fn overlap_sees_the_same_folder_and_either_one_inside_the_other() {
        let root = dir("overlap");
        let inner = root.join("steps");
        std::fs::create_dir_all(&inner).unwrap();
        let (a, b) = (root.clone(), inner.clone());
        assert!(
            overlap(std::slice::from_ref(&b), std::slice::from_ref(&a))
                .unwrap()
                .contains("inside")
        );
        assert!(
            overlap(std::slice::from_ref(&a), &[b])
                .unwrap()
                .contains("holds")
        );
        assert!(
            overlap(std::slice::from_ref(&a), &[root.join("./")])
                .unwrap()
                .contains("same")
        );
        assert!(overlap(&[inner], &[root.join("features")]).is_none());
        assert!(overlap(&[a], &[]).is_none());
    }
}
