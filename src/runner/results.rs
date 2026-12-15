//! The `FileResult` of a file: its own fields, the tags as reports write them,
//! and the one result a panicked file has.

use crate::failure::FailureKind;
use crate::feature::LoadedFeature;
use crate::report::{FileResult, ReportTag, ScenarioResult};

pub(super) fn report_tags<'a>(
    redactor: &crate::privacy::Redactor,
    tags: impl IntoIterator<Item = (&'a str, usize)>,
) -> Vec<ReportTag> {
    tags.into_iter()
        .map(|(name, line)| ReportTag {
            name: redactor.mask(&format!("@{name}")),
            line,
        })
        .collect()
}

/// The file's result, with the feature's own description and tags masked by
/// `redactor` as it stands now.
pub(super) fn file_result(
    lf: &LoadedFeature,
    redactor: &crate::privacy::Redactor,
    scenarios: Vec<ScenarioResult>,
) -> FileResult {
    let line = lf.feature.position.line;
    FileResult {
        path: lf.path.clone(),
        name: lf.feature.name.clone(),
        line,
        description: redactor.mask(lf.description(line).unwrap_or("")),
        tags: report_tags(
            redactor,
            lf.own_tags(line)
                .iter()
                .map(|(name, line)| (name.as_str(), *line)),
        ),
        scenarios,
        warnings: Vec::new(),
    }
}

/// A panic inside a file does not kill the run: the file runs as a separate
/// task, and its failure turns into that file's failure (spec §10). The
/// panic text itself is printed to stderr by the standard panic hook.
pub(super) fn panicked_file(
    lf: &LoadedFeature,
    error: &tokio::task::JoinError,
    redactor: &crate::privacy::Redactor,
) -> FileResult {
    file_result(
        lf,
        redactor,
        vec![ScenarioResult {
            name: "file run aborted".to_string(),
            line: 0,
            description: String::new(),
            tags: Vec::new(),
            // The file's own set is gone with its `World`: the run-wide one is
            // what is left to mask a payload with.
            failure: Some(redactor.mask(&format!("panic while running the file: {error}"))),
            failure_kind: Some(FailureKind::Panic),
            skipped: None,
            steps: Vec::new(),
            duration: std::time::Duration::ZERO,
        }],
    )
}
