//! `bddkit steps` — the vocabulary a tester (or an agent writing for one)
//! reads before writing a feature file.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "`allow-*-in-tests` covers only `#[test]` functions, not the helpers here"
)]

use std::process::Command;

fn steps(args: &[&str]) -> (String, Option<i32>) {
    let out = Command::new(env!("CARGO_BIN_EXE_bddkit"))
        .args(args)
        .output()
        .expect("run bddkit");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code(),
    )
}

#[test]
fn the_listing_groups_templates_by_resource_and_shows_no_regex() {
    let (out, code) = steps(&["steps", "list"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("general:"), "{out}");
    assert!(out.contains("vars:"), "{out}");
    assert!(out.contains("  I sleep <seconds> seconds"), "{out}");
    assert!(
        !out.contains("[^") && !out.contains("?P<"),
        "no raw regex may leak into the listing:\n{out}"
    );
}

#[test]
fn a_resource_argument_narrows_the_listing() {
    let (out, code) = steps(&["steps", "list", "vars"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains(r#"set variable "<name>" to "<value>""#),
        "{out}"
    );
    assert!(!out.contains("I sleep"), "{out}");
}

#[test]
fn an_unknown_resource_is_a_nothing_ran_failure() {
    let (_out, code) = steps(&["steps", "list", "nope"]);
    assert_eq!(code, Some(2));
}

#[test]
fn filter_and_verbose_narrow_to_one_step_and_describe_it() {
    // This pair is the "help for a single step" path: no `describe`
    // subcommand, just filter until one step is left.
    let (out, code) = steps(&["steps", "list", "--filter", "I sleep", "-v"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("I sleep <seconds> seconds"), "{out}");
    assert!(
        out.contains("pauses the scenario"),
        "the description must appear under -v:\n{out}"
    );
    assert!(!out.contains("set variable"), "{out}");
}

#[test]
fn a_filter_matching_nothing_is_empty_and_still_a_success() {
    let (out, code) = steps(&["steps", "list", "--filter", "I refund the order"]);
    assert_eq!(code, Some(0));
    assert!(out.trim().is_empty(), "{out}");
}

#[test]
fn json_is_machine_readable_and_carries_the_raw_pattern() {
    let (out, code) = steps(&["steps", "list", "vars", "--json"]);
    assert_eq!(code, Some(0), "{out}");
    let rows: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let rows = rows.as_array().expect("an array");
    assert!(!rows.is_empty());
    let first = &rows[0];
    assert_eq!(first["group"], "vars");
    assert!(first["template"].is_string());
    assert!(
        first["pattern"].as_str().expect("pattern").starts_with('^'),
        "the raw pattern belongs in the machine form: {first}"
    );
    assert!(first["description"].is_string());
    assert!(rows.iter().any(|row| row["kind"] == "assertion"));
}

#[test]
fn steps_list_shows_the_variable_count_steps() {
    let (out, code) = steps(&["steps", "list", "vars"]);
    assert_eq!(code, Some(0), "{out}");
    for bound in ["", "at least ", "at most "] {
        let template = format!(
            "  the JSON node \"<path>\" of variable \"<name>\" should have {bound}<count> elements\n"
        );
        assert!(out.contains(&template), "{out}");
    }
}

#[test]
fn steps_list_shows_negative() {
    let (out, code) = steps(&["steps", "list", "vars"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains(
            "  variable \"<name>\" should not contain \"<text>\"  [assertion, negative]\n"
        ),
        "{out}"
    );
    assert!(
        out.contains("  variable \"<name>\" should contain \"<text>\"\n"),
        "an unmarked step carries no marker:\n{out}"
    );
    assert_eq!(out.matches("[assertion, negative]").count(), 4, "{out}");

    let (json, code) = steps(&["steps", "list", "vars", "--json"]);
    assert_eq!(code, Some(0), "{json}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&json).expect("valid JSON");
    let negative = [
        "variable \"<name>\" should not be equal to \"<value>\"",
        "variable \"<name>\" should not contain \"<text>\"",
        "variable \"<name>\" should not match \"<pattern>\"",
        "variable \"<name>\" should not contain JSON:",
    ];
    for row in &rows {
        let marked = negative.contains(&row["template"].as_str().expect("template"));
        assert_eq!(row["negative"], marked, "{row}");
        if marked {
            assert_eq!(row["kind"], "assertion", "{row}");
        }
    }
}

#[test]
fn steps_list_json_shows_utility_on_every_step() {
    let (json, code) = steps(&["steps", "list", "--json", "--no-config"]);
    assert_eq!(code, Some(0), "{json}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&json).expect("valid JSON");
    assert!(!rows.is_empty());
    for row in &rows {
        assert!(row["utility"].is_boolean(), "{row}");
    }
    let utility = |template: &str| {
        rows.iter()
            .find(|row| row["template"] == template)
            .map(|row| row["utility"].clone())
    };
    assert_eq!(utility("I sleep <seconds> seconds"), Some(true.into()));
    assert_eq!(
        utility("variable \"<name>\" should be equal to \"<value>\""),
        Some(false.into())
    );
}

#[test]
fn the_family_help_names_the_list_subcommand() {
    let (out, code) = steps(&["steps"]);
    assert_eq!(code, Some(0), "{out}");
    // The word "list" alone appears in the examples and the description too,
    // so it would pass on almost any output. The usage line is the contract:
    // it has to be a command the reader can actually type.
    assert!(out.contains("Usage: bddkit steps"), "{out}");
    assert!(out.contains("bddkit steps list --config"), "{out}");
}

#[test]
fn a_locale_replaces_the_description_but_never_the_template() {
    let (out, code) = steps(&["steps", "list", "--filter", "I sleep", "-v", "--lang", "ru"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("I sleep <seconds> seconds"),
        "the step text a feature file must contain stays English:\n{out}"
    );
    assert!(
        !out.contains("pauses the scenario"),
        "the description must be translated:\n{out}"
    );
}

/// bddkit.dev publishes `skills/bddkit/` at each release tag, fails its build
/// when `SKILL.md` is missing, and copies `description` into an index as one
/// line — so a `>-` block, a moved file or a dangling reference breaks the
/// site, not this repo.
#[test]
fn the_agent_skill_keeps_the_front_matter_bddkit_dev_reads() {
    let skill = include_str!("../skills/bddkit/SKILL.md");
    let front = skill
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .expect("SKILL.md opens with front matter");
    let raw = front
        .lines()
        .find_map(|l| l.strip_prefix("description:"))
        .expect("a description");
    assert!(
        !raw.trim().starts_with(['>', '|']),
        "no block scalar: {raw}"
    );
    let parsed: serde_yaml_ng::Value = serde_yaml_ng::from_str(front).expect("YAML front matter");
    assert_eq!(parsed["name"].as_str(), Some("bddkit"));
    let description = parsed["description"]
        .as_str()
        .expect("a string description");
    assert!(
        description.starts_with("Use when"),
        "a single-line \"when to use\": {description}"
    );
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skills/bddkit");
    for link in skill.split("](").skip(1) {
        let target = &link[..link.find(')').expect("a closed link")];
        if !target.contains("://") {
            assert!(
                dir.join(target).is_file(),
                "SKILL.md links to a missing {target}"
            );
        }
    }
}
