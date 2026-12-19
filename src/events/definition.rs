//! What a call runs, as `step_started` shows it.

use crate::feature::display_path;
use crate::steps::StepTarget;
use std::path::Path;

/// What a call runs: the macro or the included scenario, as `step_started`
/// shows it.
pub struct Definition {
    pub(super) kind: &'static str,
    pub(super) file: String,
    pub(super) line: usize,
}

impl Definition {
    pub fn new(kind: &'static str, file: &Path, line: usize) -> Self {
        Self {
            kind,
            file: display_path(file),
            line,
        }
    }
}

/// What a step's text resolved to.
pub struct Matched {
    pub target: StepTarget,
    /// Only a call has one.
    pub definition: Option<Definition>,
}
