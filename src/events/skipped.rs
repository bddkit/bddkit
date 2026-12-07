//! `scenario_skipped`.

use super::Trace;
use crate::feature::{ExpandedScenario, LoadedFeature, ScenarioRef};

impl Trace {
    /// Takes the next `scenario` number. The caller reports skipped rows after
    /// the file's last started one, so started numbers stay 0, 1, 2… for a
    /// consumer that indexes by them and does not know this event.
    pub fn scenario_skipped(
        &mut self,
        lf: &LoadedFeature,
        sc: ScenarioRef<'_>,
        ex: &ExpandedScenario,
        reason: &str,
    ) {
        let Some(events) = &self.events else { return };
        let mut fields = self.scenario_fields(lf, sc, ex);
        fields["file"] = self.file.clone().into();
        fields["scenario"] = self.scenarios.into();
        fields["reason"] = self.redactor.mask(reason).into();
        events.emit("scenario_skipped", fields);
        self.scenarios += 1;
    }
}
