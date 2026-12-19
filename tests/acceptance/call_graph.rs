//! One static call graph over macros and includes (#364): a cycle or a nesting
//! over 16 through any mix of the two is exit 2 before the first request.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A project holding `macros.yaml`, a `features/` folder the run takes and an
/// `inc/` folder it does not, so an included file is never also a test.
fn project(name: &str, macros: &str, caller: &str, included: &[(String, String)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bddkit-callgraph-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("features")).expect("mkdir");
    std::fs::create_dir_all(dir.join("inc")).expect("mkdir");
    std::fs::write(dir.join("macros.yaml"), macros).expect("write macros");
    std::fs::write(dir.join("features/caller.feature"), caller).expect("write caller");
    for (file, text) in included {
        std::fs::write(dir.join("inc").join(file), text).expect("write included");
    }
    std::fs::write(
        dir.join("cfg.yaml"),
        "paths: [features]\nmacro_paths: [macros.yaml]\nresources:\n  api: {}\n",
    )
    .expect("write config");
    dir
}

fn bddkit(command: &str, dir: &Path) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args([command, "--config", "cfg.yaml"])
        .current_dir(dir)
        .output()
        .expect("failed to run bddkit");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

fn mixed_cycle(name: &str) -> PathBuf {
    project(
        name,
        "- step: I do A\n  do: ['I include \"inc/b.feature\"']\n",
        "Feature: f\n  Scenario: s\n    When I do A\n",
        &[(
            "b.feature".into(),
            "Feature: b\n  Scenario: sb\n    When I do A\n".into(),
        )],
    )
}

#[test]
fn a_cycle_through_a_macro_and_an_include_is_exit_two_naming_every_hop() {
    let dir = mixed_cycle("mixed");
    let (code, text) = bddkit("run", &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("cycle in macros and includes"), "{text}");
    assert_eq!(text.matches("cycle in").count(), 1, "{text}");
    // macro A, the include in its body, and the call back to A, each with its line.
    assert!(text.contains("macros.yaml:1"), "{text}");
    assert!(text.contains("I include \"inc/b.feature\""), "{text}");
    assert!(text.contains("b.feature:3 I do A"), "{text}");
    assert!(text.contains("run not started"), "{text}");
}

#[test]
fn doctor_reports_the_same_cycle_and_fails() {
    let dir = mixed_cycle("mixed-doctor");
    let (code, text) = bddkit("doctor", &dir);
    assert_ne!(code, Some(0), "{text}");
    assert!(text.contains("cycle in macros and includes"), "{text}");
}

/// `levels` calls alternating macro, include, macro, …: the feature calls
/// level 1, and the deepest level runs a built-in step.
fn alternating(name: &str, levels: usize) -> PathBuf {
    let last = "set variable \"done\" to \"1\"";
    let mut macros = String::new();
    let mut included = Vec::new();
    for level in 1..=levels {
        let next = if level == levels {
            last.to_string()
        } else if level % 2 == 1 {
            format!("I include \"inc/level{}.feature\"", level + 1)
        } else {
            format!("I do level {}", level + 1)
        };
        if level % 2 == 1 {
            macros.push_str(&format!(
                "- step: I do level {level}\n  do: ['{}']\n",
                next.replace('\'', "''")
            ));
        } else {
            included.push((
                format!("level{level}.feature"),
                format!("Feature: l{level}\n  Scenario: s{level}\n    When {next}\n"),
            ));
        }
    }
    project(
        name,
        &macros,
        "Feature: f\n  Scenario: s\n    When I do level 1\n",
        &included,
    )
}

#[test]
fn sixteen_alternating_levels_run() {
    let (code, text) = bddkit("run", &alternating("depth16", 16));
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn seventeen_alternating_levels_are_exit_two_with_the_chain() {
    let (code, text) = bddkit("run", &alternating("depth17", 17));
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("nesting exceeds 16"), "{text}");
    assert!(text.contains("I do level 17"), "{text}");
    assert!(text.contains("run not started"), "{text}");
}

/// Each macro alone nests 16 deep, which the registry accepts; the include
/// above them makes 17 from the feature, which only the feature's walk sees.
#[test]
fn an_include_above_a_sixteen_deep_macro_chain_is_exit_two() {
    let dir = alternating("depth-from-feature", 16);
    std::fs::write(
        dir.join("inc/top.feature"),
        "Feature: t\n  Scenario: st\n    When I do level 1\n",
    )
    .expect("write top");
    std::fs::write(
        dir.join("features/caller.feature"),
        "Feature: f\n  Scenario: s\n    When I include \"../inc/top.feature\"\n",
    )
    .expect("write caller");
    let (code, text) = bddkit("run", &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("nesting exceeds 16"), "{text}");
    assert!(text.contains("caller.feature:3"), "{text}");
}

/// A macro body's `I include` is followed at the registry build, so a file
/// that cannot load stops the run before the first request (it used to fail
/// the scenario at run time).
#[test]
fn an_include_in_a_macro_body_that_cannot_load_is_exit_two() {
    let dir = project(
        "missing",
        "- step: I load a missing file\n  do: ['I include \"inc/missing.feature\"']\n",
        "Feature: f\n  Scenario: s\n    When I load a missing file\n",
        &[],
    );
    let (code, text) = bddkit("run", &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("missing.feature"), "{text}");
    assert!(text.contains("macros.yaml:1"), "{text}");
}

/// Macro `i` calls macro `i + 1` three times, `levels` deep: 3^levels paths,
/// which only a walk that remembers a finished macro survives.
fn fan_out(name: &str, levels: usize) -> PathBuf {
    let mut macros = String::new();
    for level in 1..=levels {
        let next = if level == levels {
            "set variable \"done\" to \"1\"".to_string()
        } else {
            format!("I do level {}", level + 1)
        };
        macros.push_str(&format!(
            "- step: I do level {level}\n  do: ['{next}', '{next}', '{next}']\n"
        ));
    }
    project(
        name,
        &macros,
        "Feature: f\n  Scenario: s\n    When I do level 1\n",
        &[],
    )
}

#[test]
fn a_fan_out_catalog_is_checked_in_linear_time_and_the_limit_still_holds() {
    let started = std::time::Instant::now();
    let (code, text) = bddkit("doctor", &fan_out("fan16", 16));
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = bddkit("doctor", &fan_out("fan17", 17));
    assert_ne!(code, Some(0), "{text}");
    assert!(text.contains("nesting exceeds 16"), "{text}");
    assert_eq!(text.matches("nesting exceeds").count(), 1, "{text}");
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
