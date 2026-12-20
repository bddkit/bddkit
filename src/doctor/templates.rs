//! The `templates` stage of `doctor`: the folders, the catalog, and the bodies.
//! A body a selected scenario reaches is checked by the `steps` stage, as in
//! `run`; here only the ones nobody calls are, and a problem in one is a hint.
//! The `Examples` rows of every template file are checked here too.

use super::{Report, Status};
use crate::config::Config;
use crate::steps::Registry;
use crate::templates::TemplateCatalog;
use std::collections::BTreeSet;

pub(super) fn check_templates(
    report: &mut Report,
    cfg: &Config,
    registry: Option<&Registry>,
    reached: &BTreeSet<usize>,
) {
    let Some(registry) = registry else {
        return;
    };
    let catalog = registry.templates();
    for folder in &catalog.missing {
        report.push(
            "templates",
            Some(&crate::feature::display_path(folder)),
            Status::Warning,
            "the folder does not exist: every call of a template in it is an unknown step",
        );
    }
    if cfg.templates.is_empty() {
        return;
    }
    for (index, definition) in catalog.definitions.iter().enumerate() {
        if reached.contains(&index) {
            continue;
        }
        if let Err(message) = crate::validate::check_template_body(registry, index) {
            let detail = format!(
                "template {:?} is called by no scenario in this suite and would fail: {message}",
                definition.step
            );
            report.push(
                "templates",
                Some(&TemplateCatalog::site(definition)),
                Status::Warning,
                &detail,
            );
        }
    }
    // `run` refuses these rows only for a file it is asked to run on its own,
    // so for a file under `templates` they are a hint, like an unreached body.
    let no_filter = crate::feature::TagFilter::new(&[]);
    let mut seen = BTreeSet::new();
    for definition in &catalog.definitions {
        if !seen.insert(&definition.file) {
            continue;
        }
        // The catalog's copy is not marked as run on its own, so load again.
        // The catalog loaded this file a moment ago, so a failure here is not expected.
        let Ok(mut lf) = crate::feature::load(&definition.file) else {
            continue;
        };
        lf.mark_template();
        for problem in crate::validate::check_rows(registry, &lf, &no_filter) {
            let target = format!(
                "{}:{}",
                crate::feature::display_path(&problem.file),
                problem.line
            );
            report.push(
                "templates",
                Some(&target),
                Status::Warning,
                &problem.message,
            );
        }
    }
    let detail = format!(
        "{} template(s) in {} file(s), no conflict",
        catalog.definitions.len(),
        catalog.files.len()
    );
    report.push("templates", None, Status::Ok, &detail);
}
