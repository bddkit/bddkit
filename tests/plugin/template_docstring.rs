use super::{ECHO_GROUP, project, run};

const TEMPLATE: &str = r#"Feature: t
  @docstring(payload)
  Scenario: I send a script with:
    When I echo the raw doc string:
      """
      run <<payload>>
      """
"#;

#[test]
fn the_docstring_name_inside_a_raw_doc_string_step_is_exit_2() {
    let dir = project(
        "raw-slot",
        "Feature: f\n  Scenario: s\n    When I send a script with:\n      \"\"\"\n      x\n      \"\"\"\n",
        &format!("{ECHO_GROUP}templates: [steps]\n"),
    );
    std::fs::create_dir_all(dir.join("steps")).expect("mkdir");
    std::fs::write(dir.join("steps/t.feature"), TEMPLATE).expect("write");
    let out = run(&dir);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(text.contains("takes its doc string as written"), "{text}");
}

#[test]
fn the_same_refusal_holds_when_the_template_runs_on_its_own() {
    let dir = project(
        "raw-slot-alone",
        "Feature: f\n  Scenario: s\n    Given Show all variables\n",
        &format!("{ECHO_GROUP}templates: [steps]\n"),
    );
    std::fs::create_dir_all(dir.join("steps")).expect("mkdir");
    std::fs::write(
        dir.join("steps/t.feature"),
        format!("{TEMPLATE}\n    Examples:\n      | payload |\n      | x       |\n"),
    )
    .expect("write");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(["run", "steps/t.feature", "--config", "cfg.yaml"])
        .current_dir(&dir)
        .output()
        .expect("run bddkit");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(text.contains("takes its doc string as written"), "{text}");
}
