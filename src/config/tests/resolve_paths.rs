//! `paths` and `macro_paths` resolve against the config's folder (issue #301).
use super::*;

fn resolved(config_dir: &Path, body: &str) -> Config {
    load_str(
        &format!("{body}resources: {{}}\n"),
        config_dir,
        &EnvArgs::default(),
    )
    .expect("loads")
}

#[test]
fn config_paths_resolve_against_the_config_folder() {
    let c = resolved(Path::new("module"), "paths: [features]\n");
    assert_eq!(c.paths, vec![PathBuf::from("module/features")]);
}

#[test]
fn config_templates_resolve_against_the_config_folder() {
    let c = resolved(Path::new("module"), "paths: [f]\ntemplates: [steps]\n");
    assert_eq!(c.templates, vec![PathBuf::from("module/steps")]);
}

#[test]
fn config_macro_paths_resolve_against_the_config_folder() {
    let c = resolved(Path::new("module"), "paths: [f]\nmacro_paths: [macros]\n");
    assert_eq!(c.macro_paths, vec![PathBuf::from("module/macros")]);
}

#[test]
fn an_absolute_config_path_is_kept() {
    let abs = std::env::temp_dir().join("abs");
    let body = format!("paths: ['{}']\n", abs.display());
    assert_eq!(resolved(Path::new("module"), &body).paths, vec![abs]);
}

#[test]
fn a_config_in_the_working_directory_keeps_its_paths_as_written() {
    for dir in ["", "."] {
        assert_eq!(
            resolved(Path::new(dir), "paths: [features]\n").paths,
            vec![PathBuf::from("features")]
        );
    }
    let cwd = std::env::current_dir().expect("cwd");
    assert_eq!(
        resolved(&cwd.join("module"), "paths: [features]\n").paths,
        vec![PathBuf::from("module/features")],
        "a config named by an absolute path under the working directory prints relative"
    );
}

#[test]
fn load_reads_a_config_file() {
    let path = std::env::temp_dir().join("bddkit_cfg_load_reads_a_config_file.yaml");
    std::fs::write(
        &path,
        "paths: [features]\nresources:\n  api:\n    review:\n      base_url: http://review.local\n",
    )
    .expect("write config");
    let c = load(&path, &EnvArgs::default()).expect("config loads");
    // Relative to the config's folder, however that folder is spelled.
    let folder = std::path::absolute(std::env::temp_dir()).expect("absolute");
    let cwd = std::env::current_dir().expect("cwd");
    let folder = folder.strip_prefix(&cwd).unwrap_or(&folder);
    assert_eq!(c.paths, vec![folder.join("features")]);
}

#[test]
fn a_config_outside_the_working_directory_resolves_to_an_absolute_path() {
    let outside = std::path::absolute(Path::new(if cfg!(windows) { "C:\\" } else { "/" }))
        .expect("absolute")
        .join("bddkit-nowhere");
    let c = resolved(&outside, "paths: [features]\n");
    assert_eq!(c.paths, vec![outside.join("features")]);
}

// `${BDDKIT_CONFIG_DIR}` (issue #331), observed through `paths`.

/// The value as a config sees it: absolute, forward slashes on every platform.
fn expected_dir(config_dir: &str) -> String {
    std::path::absolute(config_dir)
        .expect("absolute")
        .display()
        .to_string()
        .replace('\\', "/")
}

fn expanded_dir(config_dir: &Path) -> String {
    // Double quotes on purpose: a backslash in the value would be a YAML escape.
    let c = resolved(config_dir, "paths: [\"${BDDKIT_CONFIG_DIR}\"]\n");
    c.paths[0].to_str().expect("UTF-8").to_string()
}

#[test]
fn the_config_dir_variable_is_the_absolute_folder_of_the_config() {
    assert_eq!(expanded_dir(Path::new("module")), expected_dir("module"));
}

#[test]
fn a_bare_config_name_and_a_dot_folder_both_give_the_working_directory() {
    // `--config bddkit.yaml` has the parent "", the discovered one ".".
    let cwd = expected_dir(".");
    assert!(!cwd.ends_with("/."), "{cwd}");
    assert_eq!(expanded_dir(Path::new("")), cwd);
    assert_eq!(expanded_dir(Path::new(".")), cwd);
}

#[test]
fn the_config_dir_variable_wins_over_a_dot_env_layer() {
    let dir = std::env::temp_dir().join(format!("bddkit_config_dir_var_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join(".env"), "BDDKIT_CONFIG_DIR=/elsewhere\n").expect("write");
    let dir_text = dir.to_str().expect("UTF-8");
    assert_eq!(expanded_dir(&dir), expected_dir(dir_text));
}

#[test]
fn the_config_dir_variable_has_a_bare_form_too() {
    let c = resolved(Path::new("module"), "paths: [\"$BDDKIT_CONFIG_DIR\"]\n");
    assert_eq!(c.paths[0].to_str(), Some(expected_dir("module").as_str()));
}
