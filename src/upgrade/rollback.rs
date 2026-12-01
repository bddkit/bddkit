//! `bddkit upgrade --rollback`, and its `--check`: put back the binary and the
//! lock files the last upgrade replaced. What there is to undo is read from
//! `<data>/previous/` alone, so the check and the real thing cannot disagree.

use super::report::{Change, PluginChange, Refusal, Report};
use super::{
    BINARY, Install, Options, Pending, Receipt, lock, place, sibling_of_backup, write_json,
};
use crate::plugin::manage::Context;
use anyhow::{Context as _, Result, bail};
use std::path::Path;

const NOTHING: &str =
    "nothing to roll back: no upgrade has been made, or it was already rolled back";

/// What the last upgrade left to restore.
struct Undo {
    pending: Pending,
    plugins: Vec<PluginChange>,
}

/// The record and the kept binary, and what each backed-up lock file would change.
/// `Err` is the reason there is nothing to undo.
fn read(ctx: &Context, previous: &Path) -> Result<std::result::Result<Undo, String>> {
    let record = previous.join("pending.json");
    let Ok(raw) = std::fs::read_to_string(&record) else {
        return Ok(Err(NOTHING.into()));
    };
    let pending: Pending = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse {}", record.display()))?;
    if !previous.join(BINARY).is_file() {
        return Ok(Err(format!(
            "the binary the upgrade replaced is gone: {}",
            previous.join(BINARY).display()
        )));
    }
    let mut plugins = Vec::new();
    for file in &pending.locks {
        let backup = sibling_of_backup(file);
        if !backup.is_file() {
            continue;
        }
        // The list is information: a lock file that does not parse must not
        // stop the rollback, which is what puts it right.
        let (Ok(now), Ok(before)) = (lock::read_file(file), lock::read_file(&backup)) else {
            continue;
        };
        let layer = ctx
            .targets(None)
            .into_iter()
            .find(|target| &target.lock == file)
            .map_or_else(|| file.display().to_string(), |target| target.label);
        let mut names: Vec<&str> = Vec::new();
        for entry in now.iter().chain(&before) {
            if !names.contains(&entry.name.as_str()) {
                names.push(&entry.name);
            }
        }
        for name in names {
            let version = |entries: &[lock::LockEntry]| {
                entries
                    .iter()
                    .find(|e| e.name == name)
                    .and_then(|e| e.version.clone())
            };
            let (from, to) = (version(&now), version(&before));
            if from != to {
                plugins.push(PluginChange {
                    name: name.to_string(),
                    from,
                    to,
                    layer: layer.clone(),
                });
            }
        }
    }
    Ok(Ok(Undo { pending, plugins }))
}

pub(super) fn run(
    ctx: &Context,
    opts: &Options,
    install: &Install,
    report: &mut Report,
) -> Result<i32> {
    let undo = match read(ctx, &install.previous)? {
        Ok(undo) => undo,
        Err(reason) if opts.check => {
            if !opts.json {
                println!("{reason}");
            }
            report.possible = Some(false);
            report.refusals.push(Refusal {
                what: "rollback".into(),
                reason,
                command: None,
            });
            return Ok(0);
        }
        Err(reason) => bail!(reason),
    };
    let Undo { pending, plugins } = undo;
    if pending.from != pending.to {
        report.core = Some(Change {
            from: pending.to.clone(),
            to: pending.from.clone(),
        });
    }
    report.plugins = plugins;
    if opts.check {
        report.possible = Some(true);
        if !opts.json {
            print_plan(report);
        }
        return Ok(0);
    }
    report.changed = true;
    restore(opts, install, &pending)?;
    Ok(0)
}

fn print_plan(report: &Report) {
    if let Some(core) = &report.core {
        println!("bddkit {} → {}", core.from, core.to);
    }
    for plugin in &report.plugins {
        println!(
            "{} {} → {} ({})",
            plugin.name,
            plugin.from.as_deref().unwrap_or(super::NOT_INSTALLED),
            plugin.to.as_deref().unwrap_or(super::NOT_INSTALLED),
            plugin.layer
        );
    }
    println!("a rollback is possible");
}

fn restore(opts: &Options, install: &Install, pending: &Pending) -> Result<()> {
    // A plugins-only upgrade kept the binary it ran as: nothing to put back.
    if pending.from != pending.to {
        place(&install.previous.join(BINARY), &install.managed)?;
    }
    let mut report: Vec<String> = Vec::new();
    for lock in &pending.locks {
        match std::fs::rename(sibling_of_backup(lock), lock) {
            Ok(()) => report.push(format!("restored {}", lock.display())),
            // Restored by an earlier attempt that stopped later on, or lost:
            // a retry must be able to finish, and the output must not claim
            // a restore that did not happen.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                report.push(format!("{}: no backup left, unchanged", lock.display()));
            }
            Err(e) => {
                return Err(e).with_context(|| format!("failed to restore {}", lock.display()));
            }
        }
    }
    write_json(
        &install.receipt_path,
        &Receipt {
            path: install.receipt.path.clone(),
            version: pending.from.clone(),
            target: install.receipt.target.clone(),
        },
    )?;
    let _ = std::fs::remove_dir_all(&install.previous);
    if opts.json {
        return Ok(());
    }
    if pending.from != pending.to {
        println!("bddkit {} → {}", pending.to, pending.from);
    }
    for line in report {
        println!("{line}");
    }
    if !pending.locks.is_empty() {
        println!(
            "lock files are back as they were before the upgrade, including any change made to them since"
        );
    }
    Ok(())
}
