//! What `bddkit upgrade --json` prints: one object, whatever the outcome. It
//! is filled in as the run goes, so a refusal or an error still carries the
//! plan that was made before it; `command::run` prints it once, at the end.

use super::{Move, Plan, REPO, Row};
use crate::plugin::manage::Fetched;
use crate::privacy;
use serde::Serialize;

/// A version that moves.
#[derive(Serialize)]
pub struct Change {
    pub from: String,
    pub to: String,
}

/// A plugin that moves. A side that is `null` is a plugin that was not there:
/// installed because the suite needs it, or removed by a rollback.
#[derive(Serialize)]
pub struct PluginChange {
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub layer: String,
}

/// Something that stops the upgrade or the rollback, or that `--force` skipped.
#[derive(Serialize)]
pub struct Refusal {
    pub what: String,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl From<&Row> for Refusal {
    fn from(row: &Row) -> Self {
        Self {
            what: row.what.clone(),
            reason: row.reason.clone(),
            command: None,
        }
    }
}

#[derive(Serialize)]
pub struct ErrorText {
    pub message: String,
}

impl From<String> for ErrorText {
    fn from(message: String) -> Self {
        Self { message }
    }
}

#[derive(Serialize)]
pub struct Report {
    /// `upgrade` or `rollback`.
    pub action: &'static str,
    /// Only a plan: nothing was written.
    pub check: bool,
    /// This run wrote something.
    pub changed: bool,
    /// Only for a rollback check: whether there is anything to undo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub possible: Option<bool>,
    /// The binary, absent when it stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core: Option<Change>,
    pub plugins: Vec<PluginChange>,
    /// Entries listed and never changed: hand-written ones and project layers.
    pub left: Vec<String>,
    pub refusals: Vec<Refusal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorText>,
}

impl Report {
    pub fn new(rollback: bool, check: bool) -> Self {
        Self {
            action: if rollback { "rollback" } else { "upgrade" },
            check,
            changed: false,
            possible: None,
            core: None,
            plugins: Vec::new(),
            left: Vec::new(),
            refusals: Vec::new(),
            error: None,
        }
    }

    /// The plan of an upgrade: the binary when it moves, every plugin that
    /// moves, what is left alone and what has no release.
    pub(super) fn plan(&mut self, core: Option<(&str, &str)>, plan: &Plan) {
        self.core = core.map(|(from, to)| Change {
            from: from.to_string(),
            to: to.to_string(),
        });
        self.plugins = plan
            .moves
            .iter()
            .map(|planned| PluginChange {
                name: planned.name.clone(),
                from: (planned.from != super::NOT_INSTALLED).then(|| planned.from.clone()),
                to: Some(planned.to.clone()),
                layer: planned.target.label.clone(),
            })
            .collect();
        self.left.clone_from(&plan.left);
        self.refusals = plan.blocked.iter().map(Refusal::from).collect();
    }

    /// An upgrade that was written: what moved, and what `--force` left.
    pub(super) fn applied(&mut self, fetched: &[(&Move, Fetched)], refused: &[Row]) {
        self.changed = true;
        self.plugins.retain(|change| {
            fetched
                .iter()
                .any(|(m, _)| m.name == change.name && m.target.label == change.layer)
        });
        self.refusals.extend(refused.iter().map(Refusal::from));
    }

    /// The binary is not one the installer put there.
    pub(super) fn not_ours(&mut self, exe: &std::path::Path) {
        self.refusals.push(Refusal {
            what: exe.display().to_string(),
            reason:
                "not installed by install.sh / install.ps1, so `bddkit upgrade` will not replace it"
                    .into(),
            command: Some(installer_command()),
        });
    }

    /// Text that may quote a secret goes through the privacy filter, as on stderr.
    pub fn masked(mut self) -> Self {
        for row in &mut self.refusals {
            row.reason = privacy::mask_text(&row.reason);
        }
        self.left = self
            .left
            .iter()
            .map(|row| privacy::mask_text(row))
            .collect();
        self
    }

    #[expect(
        clippy::expect_used,
        reason = "a struct of strings and numbers always serializes"
    )]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("the report serializes")
    }
}

/// The documented way to put a binary where `upgrade` can replace it.
pub(super) fn installer_command() -> String {
    let url = |file: &str| format!("https://raw.githubusercontent.com/{REPO}/main/{file}");
    if cfg!(windows) {
        format!("irm {} | iex", url("install.ps1"))
    } else {
        format!("curl -fsSL {} | sh", url("install.sh"))
    }
}
