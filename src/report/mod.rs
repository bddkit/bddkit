pub mod command;
pub mod embed;
pub mod html;
pub mod markdown;
pub mod model;
pub mod progress;

use crate::failure::FailureKind;
use crate::feature::display_path;
use anyhow::{Context, Result};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The three outcomes a step can have once a run has started. Nothing else:
/// an unknown step is refused before the first request and never gets here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Passed,
    Failed,
    Skipped,
}

impl StepStatus {
    fn as_str(self) -> &'static str {
        match self {
            StepStatus::Passed => "passed",
            StepStatus::Failed => "failed",
            StepStatus::Skipped => "skipped",
        }
    }
}

#[derive(Debug)]
pub struct StepResult {
    pub keyword: String,
    /// The raw feature text, never interpolated: two runs' reports differ
    /// only in results and timings.
    pub text: String,
    pub line: usize,
    pub status: StepStatus,
    pub duration: Duration,
    /// Non-fatal notices raised while this step ran. Printed even for a
    /// passing scenario, unlike a failure dump.
    pub warnings: Vec<String>,
}

/// A tag as Cucumber JSON writes it: the name with its `@`, and the line it is
/// written on. Already masked: the writer only reads what the result holds.
#[derive(Debug, Clone)]
pub struct ReportTag {
    pub name: String,
    pub line: usize,
}

#[derive(Debug)]
pub struct ScenarioResult {
    pub name: String,
    pub line: usize,
    /// The text under the `Scenario:` line, `""` for none.
    pub description: String,
    /// The tags the filter saw: its own, its rule's, then the feature's.
    pub tags: Vec<ReportTag>,
    pub failure: Option<String>,
    /// The class of `failure`; set exactly when `failure` is.
    pub failure_kind: Option<FailureKind>,
    /// Why the scenario did not run (`@requires`); `None` for one that ran.
    pub skipped: Option<String>,
    pub steps: Vec<StepResult>,
    pub duration: Duration,
}

#[derive(Debug)]
pub struct FileResult {
    pub path: PathBuf,
    /// The text after `Feature:`.
    pub name: String,
    /// The line of the `Feature:` keyword.
    pub line: usize,
    pub description: String,
    /// The feature's own tags.
    pub tags: Vec<ReportTag>,
    pub scenarios: Vec<ScenarioResult>,
    /// What the plugins' end hooks warned of, already masked.
    pub warnings: Vec<String>,
}

impl FileResult {
    pub fn failed(&self) -> usize {
        self.scenarios
            .iter()
            .filter(|s| s.failure.is_some())
            .count()
    }

    pub fn skipped(&self) -> usize {
        self.scenarios
            .iter()
            .filter(|s| s.skipped.is_some())
            .count()
    }

    /// The scenarios that ran, passed or failed.
    pub fn ran(&self) -> usize {
        self.scenarios.len() - self.skipped()
    }

    fn duration(&self) -> Duration {
        self.scenarios.iter().map(|s| s.duration).sum()
    }
}

/// The reasons of several skipped rows as one: each requirement once, in the
/// order first seen. A tag cannot hold a space, so `; ` only ever separates two
/// reasons.
pub fn distinct_reasons<'a>(reasons: impl IntoIterator<Item = &'a str>) -> String {
    let mut seen = std::collections::HashSet::new();
    let distinct: Vec<&str> = reasons
        .into_iter()
        .flat_map(|why| why.split("; "))
        .filter(|reason| seen.insert(*reason))
        .collect();
    distinct.join("; ")
}

/// Collects a whole file's output into one string. The caller prints it with one
/// `print!`: under a parallel run, line-by-line printing from eight workers
/// gets interleaved right in the middle of a failed request's dump.
pub fn render_file(r: &FileResult) -> String {
    let mark = if r.failed() == 0 { "✓" } else { "✗" };
    // A file nothing of which ran is its SKIP line alone: a ✓ would read as
    // a pass.
    if r.skipped() > 0 && r.ran() == 0 {
        let reasons = distinct_reasons(r.scenarios.iter().filter_map(|s| s.skipped.as_deref()));
        return format!("SKIP {}: {}\n", display_path(&r.path), reasons);
    }
    let mut out = format!(
        "  {mark} {} — scenarios: {}\n",
        display_path(&r.path),
        r.ran()
    );
    for s in &r.scenarios {
        if let Some(why) = &s.skipped {
            let _ = writeln!(
                out,
                "SKIP {}:{} › {}: {why}",
                display_path(&r.path),
                s.line,
                s.name
            );
        }
        for step in &s.steps {
            for w in &step.warnings {
                out.push_str(&format!(
                    "\nWARN  {}:{} › {}\n  {w}\n",
                    display_path(&r.path),
                    step.line,
                    step.text
                ));
            }
        }
        if let Some(f) = &s.failure {
            out.push_str(&format!(
                "\nFAIL  {}:{} › {}\n{f}\n",
                display_path(&r.path),
                s.line,
                s.name
            ));
        }
    }
    for w in &r.warnings {
        out.push_str(&format!(
            "\nWARN  {} › plugin hook\n  {w}\n",
            display_path(&r.path)
        ));
    }
    out
}

/// `files: 12, scenarios: 310, failed: 5 (4 assertion, 1 transport)`; the
/// split appears only when something failed, in the order the classes are
/// declared.
fn summary_line(results: &[FileResult]) -> String {
    let files = results.len();
    let scenarios: usize = results.iter().map(FileResult::ran).sum();
    let failed: usize = results.iter().map(FileResult::failed).sum();
    let skipped: usize = results.iter().map(FileResult::skipped).sum();
    let mut line = format!("files: {files}, scenarios: {scenarios}, failed: {failed}");
    let mut by_kind = std::collections::BTreeMap::new();
    for scenario in results.iter().flat_map(|r| &r.scenarios) {
        if scenario.failure.is_some() {
            let kind = scenario.failure_kind.unwrap_or(FailureKind::Unclassified);
            *by_kind.entry(kind).or_insert(0usize) += 1;
        }
    }
    if !by_kind.is_empty() {
        let split: Vec<String> = by_kind
            .iter()
            .map(|(kind, n)| format!("{n} {kind}"))
            .collect();
        let _ = write!(line, " ({})", split.join(", "));
    }
    if skipped > 0 {
        let _ = write!(line, ", skipped: {skipped}");
    }
    line
}

pub fn print_summary(results: &[FileResult], run_id: &str) -> i32 {
    let failed: usize = results.iter().map(FileResult::failed).sum();
    println!("\nrun {run_id}");
    println!("{}", summary_line(results));
    i32::from(failed != 0)
}

/// Creates (truncates) a report file before anything runs. A run that dies on
/// its config then leaves an empty file a parser rejects loudly, rather than
/// yesterday's green one.
pub fn prepare(path: &Path) -> Result<()> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::File::create(path).map(drop))
        .with_context(|| format!("cannot create the report file {}", path.display()))
}

pub fn write_junit(results: &[FileResult], path: &Path) -> Result<()> {
    save(path, junit(results))
}

pub fn write_cucumber_json(results: &[FileResult], path: &Path) -> Result<()> {
    save(path, serde_json::to_vec_pretty(&cucumber_json(results))?)
}

fn save(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    std::fs::write(path, bytes)
        .with_context(|| format!("cannot write the report file {}", path.display()))
}

/// Escapes text for an element body or a quoted attribute. A failure text can
/// carry anything a response body can, including the NUL bytes of the
/// `<<null>>` sentinel; XML 1.0 has no way to write those, escaped or not,
/// so they become U+FFFD rather than a file the CI parser rejects.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{FFFE}' || c == '\u{FFFF}' => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out
}

/// Written only when there is something to count, so a run without
/// `@requires` writes the report it always did.
fn skipped_attribute(skipped: usize) -> String {
    if skipped == 0 {
        String::new()
    } else {
        format!(" skipped=\"{skipped}\"")
    }
}

/// The reason of a skipped scenario, or a failure no step owns — a plugin
/// reset, a panicked file, which would otherwise leave a scenario whose steps
/// are all skipped and which a reader counts as skipped. The hook slot is where
/// both belong.
fn before_hook(s: &ScenarioResult, nanos: u64) -> Option<serde_json::Value> {
    let (status, message) = match (&s.skipped, &s.failure) {
        (Some(why), _) => ("skipped", why),
        (None, Some(failure)) if !s.steps.iter().any(|st| st.status == StepStatus::Failed) => {
            ("failed", failure)
        }
        _ => return None,
    };
    Some(serde_json::json!([{
        "result": { "status": status, "duration": nanos, "error_message": message }
    }]))
}

/// One `<testsuite>` per feature file, one `<testcase>` per scenario — the
/// Cucumber-JVM layout, so a dashboard groups by file. The steps go into
/// `<system-out>`, since JUnit has no level below a test case.
fn junit(results: &[FileResult]) -> String {
    let tests: usize = results.iter().map(|r| r.scenarios.len()).sum();
    let failures: usize = results.iter().map(FileResult::failed).sum();
    let time: f64 = results.iter().map(|r| r.duration().as_secs_f64()).sum();
    let skipped = skipped_attribute(results.iter().map(FileResult::skipped).sum());
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites tests=\"{tests}\" failures=\"{failures}\"{skipped} time=\"{time:.3}\">\n"
    );
    for r in results {
        let file = xml(&display_path(&r.path));
        let _ = writeln!(
            out,
            "  <testsuite name=\"{file}\" tests=\"{}\" failures=\"{}\"{} time=\"{:.3}\">",
            r.scenarios.len(),
            r.failed(),
            skipped_attribute(r.skipped()),
            r.duration().as_secs_f64()
        );
        for s in &r.scenarios {
            let _ = writeln!(
                out,
                "    <testcase name=\"{}\" classname=\"{file}\" time=\"{:.3}\">",
                xml(&s.name),
                s.duration.as_secs_f64()
            );
            if let Some(f) = &s.failure {
                let message = f.lines().next().unwrap_or_default().trim();
                let _ = writeln!(
                    out,
                    "      <failure type=\"{}\" message=\"{}\">{}</failure>",
                    s.failure_kind.unwrap_or(FailureKind::Unclassified),
                    xml(message),
                    xml(f)
                );
            }
            if let Some(why) = &s.skipped {
                let _ = writeln!(out, "      <skipped message=\"{}\"/>", xml(why));
            }
            out.push_str("      <system-out>");
            for st in &s.steps {
                let _ = write!(
                    out,
                    "\n{}{} ... {} ({:.3}s)",
                    xml(&st.keyword),
                    xml(&st.text),
                    st.status.as_str(),
                    st.duration.as_secs_f64()
                );
            }
            out.push_str("\n      </system-out>\n    </testcase>\n");
        }
        out.push_str("  </testsuite>\n");
    }
    out.push_str("</testsuites>\n");
    out
}

/// The shape cucumber-html-reporter and Allure accept. Durations are in
/// nanoseconds, as cucumber-js and Cucumber-JVM write them.
fn cucumber_json(results: &[FileResult]) -> serde_json::Value {
    use serde_json::json;
    let id = |name: &str| name.to_lowercase().replace(' ', "-");
    let nanos = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
    let tags = |tags: &[ReportTag]| -> Vec<_> {
        tags.iter()
            .map(|t| json!({"name": t.name, "line": t.line}))
            .collect()
    };
    let features: Vec<_> = results
        .iter()
        .map(|r| {
            let elements: Vec<_> = r
                .scenarios
                .iter()
                .map(|s| {
                    let steps: Vec<_> = s
                        .steps
                        .iter()
                        .map(|st| {
                            let mut result = json!({
                                "status": st.status.as_str(),
                                "duration": nanos(st.duration),
                            });
                            if st.status == StepStatus::Failed {
                                result["error_message"] = json!(s.failure);
                            }
                            json!({
                                "keyword": st.keyword,
                                "name": st.text,
                                "line": st.line,
                                "result": result,
                            })
                        })
                        .collect();
                    let mut element = json!({
                        "id": format!("{};{}", id(&r.name), id(&s.name)),
                        "keyword": "Scenario",
                        "name": s.name,
                        "description": s.description,
                        "line": s.line,
                        "tags": tags(&s.tags),
                        "type": "scenario",
                        "steps": steps,
                    });
                    if let Some(hook) = before_hook(s, nanos(s.duration)) {
                        element["before"] = hook;
                    }
                    element
                })
                .collect();
            json!({
                "uri": display_path(&r.path),
                "id": id(&r.name),
                "keyword": "Feature",
                "name": r.name,
                "description": r.description,
                "line": r.line,
                "tags": tags(&r.tags),
                "elements": elements,
            })
        })
        .collect();
    json!(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(failure: Option<&str>) -> FileResult {
        FileResult {
            path: PathBuf::from("features/auth.feature"),
            name: "auth".to_string(),
            line: 1,
            description: String::new(),
            tags: Vec::new(),
            warnings: Vec::new(),
            scenarios: vec![ScenarioResult {
                name: "user login".to_string(),
                line: 34,
                description: String::new(),
                tags: Vec::new(),
                failure: failure.map(str::to_string),
                failure_kind: failure.map(|_| FailureKind::Assertion),
                skipped: None,
                steps: Vec::new(),
                duration: Duration::from_millis(5),
            }],
        }
    }

    #[test]
    fn a_passing_file_renders_a_single_summary_line() {
        let out = render_file(&result(None));
        assert_eq!(
            out.lines().count(),
            1,
            "extra lines break the atomicity of the output: {out:?}"
        );
        assert!(out.contains("✓"), "{out}");
        assert!(out.contains("features/auth.feature"), "{out}");
    }

    #[test]
    fn a_failing_file_renders_the_mark_scenario_and_dump_in_one_string() {
        // Everything about the file must come back as ONE string:
        // piecemeal printing interleaves output when concurrency > 1.
        let out = render_file(&result(Some("  the response code is 200\nexpected: 200")));
        assert!(out.contains("✗"), "{out}");
        assert!(out.contains("FAIL"), "{out}");
        assert!(out.contains("features/auth.feature:34"), "{out}");
        assert!(out.contains("user login"), "{out}");
        assert!(out.contains("expected: 200"), "{out}");
    }

    #[test]
    fn a_step_warning_appears_in_the_report_of_a_passing_scenario() {
        let r = FileResult {
            path: PathBuf::from("features/vars.feature"),
            name: "vars".to_string(),
            line: 1,
            description: String::new(),
            tags: Vec::new(),
            warnings: Vec::new(),
            scenarios: vec![ScenarioResult {
                name: "shadowed global".to_string(),
                line: 5,
                description: String::new(),
                tags: Vec::new(),
                failure: None,
                failure_kind: None,
                skipped: None,
                steps: vec![StepResult {
                    keyword: "When".to_string(),
                    text: r#"set variable "x" to "b" global"#.to_string(),
                    line: 7,
                    status: StepStatus::Passed,
                    duration: Duration::ZERO,
                    warnings: vec!["variable \"x\" is shadowed".to_string()],
                }],
                duration: Duration::ZERO,
            }],
        };
        let out = render_file(&r);
        assert!(out.contains("✓"), "the scenario still passes: {out}");
        assert!(out.contains("WARN"), "{out}");
        assert!(out.contains("features/vars.feature:7"), "{out}");
        assert!(out.contains("variable \"x\" is shadowed"), "{out}");
    }

    #[test]
    fn every_failed_scenario_of_a_file_appears_in_the_same_string() {
        let r = FileResult {
            path: PathBuf::from("f.feature"),
            name: "f".into(),
            line: 1,
            description: String::new(),
            tags: Vec::new(),
            warnings: Vec::new(),
            scenarios: vec![
                ScenarioResult {
                    name: "first".into(),
                    line: 3,
                    description: String::new(),
                    tags: Vec::new(),
                    failure: Some("reason A".into()),
                    failure_kind: Some(FailureKind::Assertion),
                    skipped: None,
                    steps: Vec::new(),
                    duration: Duration::ZERO,
                },
                ScenarioResult {
                    name: "second".into(),
                    line: 9,
                    description: String::new(),
                    tags: Vec::new(),
                    failure: Some("reason B".into()),
                    failure_kind: Some(FailureKind::Transport),
                    skipped: None,
                    steps: Vec::new(),
                    duration: Duration::ZERO,
                },
            ],
        };
        let out = render_file(&r);
        assert!(
            out.contains("reason A") && out.contains("reason B"),
            "{out}"
        );
    }

    fn failed_with(kind: FailureKind) -> FileResult {
        let mut r = result(Some("boom"));
        r.scenarios[0].failure_kind = Some(kind);
        r
    }

    #[test]
    fn the_junit_failure_carries_its_type() {
        let out = junit(&[failed_with(FailureKind::Transport)]);
        assert!(
            out.contains("<failure type=\"transport\" message="),
            "{out}"
        );
    }

    #[test]
    fn the_summary_line_splits_failures_by_class() {
        let mut files = vec![
            failed_with(FailureKind::Transport),
            failed_with(FailureKind::Assertion),
            failed_with(FailureKind::Assertion),
        ];
        assert_eq!(
            summary_line(&files),
            "files: 3, scenarios: 3, failed: 3 (2 assertion, 1 transport)"
        );
        files.clear();
        files.push(result(None));
        assert_eq!(summary_line(&files), "files: 1, scenarios: 1, failed: 0");
    }

    #[test]
    fn junit_stays_well_formed_whatever_the_failure_contains() {
        let out = junit(&[result(Some(
            "  ]]> <tag attr=\"q\"> & \u{0}__bddkit_null__\u{0} \u{1}",
        ))]);
        let package = sxd_document::parser::parse(&out)
            .unwrap_or_else(|e| panic!("must parse: {e:?}\n{out}"));
        let failure = sxd_xpath::evaluate_xpath(&package.as_document(), "//failure")
            .expect("xpath")
            .string();
        assert!(failure.contains("]]> <tag attr=\"q\"> &"), "{failure}");
        assert!(
            !failure.contains('\u{0}'),
            "NUL cannot exist in XML: {failure}"
        );
    }

    #[test]
    fn a_failure_no_step_owns_lands_in_the_before_hook() {
        let json = cucumber_json(&[result(Some("panic while running the file"))]);
        let element = &json[0]["elements"][0];
        assert_eq!(element["before"][0]["result"]["status"], "failed", "{json}");
        assert_eq!(json[0]["name"], "auth", "{json}");
    }
}
