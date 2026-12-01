//! The command line of `bddkit upgrade`: its arguments, and the one place that
//! turns a run into an exit code, an error on stderr and, with `--json`, the
//! report on stdout.

use super::{Options, Report};
use crate::{config, dirs, plugin, privacy, telemetry};
use anyhow::Result;
use clap::Args;
use std::path::PathBuf;

#[derive(Args)]
#[command(after_help = "Examples:
  bddkit upgrade --check          what would change, changing nothing
  bddkit upgrade                  to the latest release, and every plugin to its latest
  bddkit upgrade --version 0.4.1  to a given release, older ones included
  bddkit upgrade --rollback       back to the version the last upgrade replaced
  bddkit upgrade --check --json   the plan as JSON, for a program
  bddkit upgrade --rollback --check --json   what a rollback would restore")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one bool per command-line switch"
)]
pub struct UpgradeArgs {
    /// Show the plan, change nothing (with `--rollback`: what it would restore)
    #[arg(long)]
    check: bool,
    /// Upgrade to this release instead of the latest
    #[arg(long = "version", value_name = "VERSION", conflicts_with = "rollback")]
    target_version: Option<String>,
    /// Restore the binary and lock files the last upgrade replaced
    #[arg(long)]
    rollback: bool,
    /// Upgrade even when a plugin has no release for an ABI the new bddkit accepts, leaving it as it is
    #[arg(long)]
    force: bool,
    /// Do not ask: required where there is no terminal
    #[arg(long, short = 'y')]
    yes: bool,
    /// Print one JSON object on stdout instead of text; asks nothing, so it needs `--yes` or `--check`
    #[arg(long)]
    json: bool,
    /// Only used to find the project's `.bddkit/` [default: $BDDKIT_CONFIG, else ./bddkit.yaml or ./bddkit.yml]
    #[arg(long)]
    config: Option<PathBuf>,
    /// Use this directory only, skipping the shared, user and project layers
    /// (overrides $BDDKIT_DIR)
    #[arg(long = "bddkit-dir")]
    bddkit_dir: Option<PathBuf>,
}

/// Every failure is exit 1, like `plugin`: nothing ran that a 2 would date.
pub async fn run(args: UpgradeArgs) -> Result<i32> {
    let started = std::time::Instant::now();
    let setting =
        telemetry::command::Setting::discover(args.config.as_deref(), args.bddkit_dir.clone()).ok();
    let mut note = telemetry::payload::UpgradeInfo::default();
    let mut report = Report::new(args.rollback, args.check);
    let json = args.json;
    let outcome: Result<i32> = async {
        let resolved = config::resolve_config_path(args.config.as_deref())?;
        let config_dir = match &resolved {
            Some(resolved) => crate::config_dir(&resolved.path).to_path_buf(),
            None => PathBuf::from("."),
        };
        let bddkit_dir = args.bddkit_dir.clone();
        let ctx =
            plugin::manage::Context::new(dirs::Env::from_process(args.bddkit_dir), &config_dir)?;
        super::run(
            &ctx,
            &Options {
                check: args.check,
                version: args.target_version,
                rollback: args.rollback,
                force: args.force,
                yes: args.yes,
                json,
                config: resolved.map(|resolved| resolved.path),
                bddkit_dir,
            },
            &mut note,
            &mut report,
        )
        .await
    }
    .await;
    let code = outcome.unwrap_or_else(|error| {
        let message = privacy::mask_text(&format!("{error:#}"));
        eprintln!("error: {message}");
        report.error = Some(message.into());
        1
    });
    if json {
        println!("{}", report.masked().to_json());
    }
    let mut payload = telemetry::payload::Payload::new(
        telemetry::payload::Command::Upgrade,
        code,
        started.elapsed(),
    );
    payload.upgrade = Some(note);
    telemetry::command::record_if_on(setting.as_ref(), &payload).await;
    Ok(code)
}
