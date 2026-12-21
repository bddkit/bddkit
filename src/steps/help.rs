//! The step vocabulary as a human reads it: `bddkit steps`.

use super::StepKind;
use std::collections::BTreeMap;

/// Only non-English locales are files. English is the `description` in the step
/// table itself, fifteen characters from the pattern it describes, where the
/// compiler makes a new step declare one.
const LOCALES: &[(&str, &str)] = &[
    ("ru", include_str!("../../locales/steps.ru.yaml")),
    ("lv", include_str!("../../locales/steps.lv.yaml")),
];

/// The overlay for one language, empty for English and for anything unknown.
#[expect(
    clippy::panic,
    reason = "compiled-in data, pinned by `every_embedded_locale_parses_and_names_real_steps`"
)]
pub fn translations(lang: &str) -> BTreeMap<String, String> {
    LOCALES
        .iter()
        .find(|(code, _)| *code == lang)
        .map(|(code, text)| {
            serde_yaml_ng::from_str(text)
                .unwrap_or_else(|error| panic!("embedded locale {code} is malformed: {error}"))
        })
        .unwrap_or_default()
}

/// The translated description, else the English one. The fallback is per step
/// and not per file: a translation always lags the steps added since it was
/// written, and a blank line helps nobody.
pub fn describe<'a>(id: &str, english: &'a str, overlay: &'a BTreeMap<String, String>) -> &'a str {
    overlay.get(id).map_or(english, String::as_str)
}

/// `--lang`, else `BDDKIT_LANG`, else English.
pub fn language(explicit: Option<&str>) -> String {
    explicit
        .map(str::to_string)
        .or_else(|| std::env::var("BDDKIT_LANG").ok())
        .unwrap_or_else(|| "en".to_string())
}

/// One listed step. `pattern` is the raw regex, carried in the machine form
/// only: the text form is read by agents, where every character costs.
#[derive(Debug, Clone, serde::Serialize)]
pub struct StepRow {
    pub group: String,
    pub template: String,
    pub pattern: String,
    pub kind: &'static str,
    /// An assertion that passes when something is absent or does not match.
    pub negative: bool,
    /// The step prepares or waits; a viewer may fold it away.
    pub utility: bool,
    /// The variables a plugin step declares it leaves behind, as written
    /// (`{name}` stays unfilled). `null` when the step declares no effects at
    /// all, and for every builtin (their writers are host code); `[]` when it
    /// declares `reads` or `writes` but no `sets_vars`.
    pub sets_vars: Option<Vec<String>>,
    pub description: Option<String>,
    /// Where the step is defined: `builtin`, `plugin`, `template` or `macro`.
    pub source: &'static str,
    /// Where a template or a macro is written; `None` for a step of the binary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// A template's or a macro's parameters, with their types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Vec<ParamRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exports: Option<Vec<String>>,
    /// The caller variables a template reads (`@imports`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imports: Option<Vec<String>>,
    /// A template's own `@requires` tags, as `env:NAME` or `cmd:NAME`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Vec<String>>,
    /// The variable a template's `@docstring(<name>)` takes the caller's doc string into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docstring: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ParamRow {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: &'static str,
}

impl StepRow {
    pub fn new(
        group: String,
        template: String,
        pattern: String,
        kind: StepKind,
        utility: bool,
        sets_vars: Option<Vec<String>>,
        description: Option<String>,
    ) -> Self {
        let (kind, negative) = match kind {
            StepKind::Action => ("action", false),
            StepKind::Assertion { negative, .. } => ("assertion", negative),
        };
        Self {
            group,
            template,
            pattern,
            kind,
            negative,
            utility,
            sets_vars,
            description,
            source: "builtin",
            file: None,
            line: None,
            params: None,
            exports: None,
            imports: None,
            requires: None,
            docstring: None,
        }
    }
}

/// The templates and macros of a suite.
pub fn catalog_rows(cfg: &crate::config::Config) -> anyhow::Result<Vec<StepRow>> {
    let mut rows = template_rows(
        &crate::templates::TemplateCatalog::load(&cfg.templates).map_err(anyhow::Error::msg)?,
    );
    rows.extend(macro_rows(
        &crate::macros::MacroCatalog::load(&cfg.macro_paths).map_err(anyhow::Error::msg)?,
    ));
    Ok(rows)
}

/// One row per template, called like a step. The description is the first line
/// of the free text under `Scenario:`.
pub fn template_rows(catalog: &crate::templates::TemplateCatalog) -> Vec<StepRow> {
    catalog
        .definitions
        .iter()
        .map(|def| {
            let sc = def.scenario();
            let description = def
                .feature()
                .description(def.line)
                .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
                .map(str::to_string);
            let requires = def
                .feature()
                .effective_tags(sc, None)
                .into_iter()
                .filter_map(|(tag, _)| crate::runner::requires::declared(tag))
                .collect();
            let mut row = call_row(
                "templates",
                "template",
                &def.compiled,
                description,
                &def.file,
                def.line,
                &def.exports,
            );
            row.requires = Some(requires);
            row.imports = Some(def.imports.clone());
            row.docstring.clone_from(&def.docstring);
            row
        })
        .collect()
}

/// One row per macro; a macro has no description and no tags.
pub fn macro_rows(catalog: &crate::macros::MacroCatalog) -> Vec<StepRow> {
    catalog
        .definitions
        .iter()
        .map(|def| {
            call_row(
                "macros",
                "macro",
                &def.compiled,
                None,
                &def.source,
                def.line,
                &def.exports,
            )
        })
        .collect()
}

fn call_row(
    group: &str,
    source: &'static str,
    compiled: &crate::steps::expression::Compiled,
    description: Option<String>,
    file: &std::path::Path,
    line: usize,
    exports: &[String],
) -> StepRow {
    StepRow {
        group: group.to_string(),
        template: compiled.template.clone(),
        pattern: compiled.regex.as_str().to_string(),
        kind: "call",
        negative: false,
        utility: false,
        sets_vars: None,
        description,
        source,
        file: Some(crate::feature::display_path(file)),
        line: Some(line),
        params: Some(
            compiled
                .params
                .iter()
                .map(|p| ParamRow {
                    name: p.name.clone(),
                    ty: p.ty.name,
                })
                .collect(),
        ),
        exports: Some(exports.to_vec()),
        imports: None,
        requires: None,
        docstring: None,
    }
}

/// Every builtin. Plugin rows are appended by the caller — they are the only
/// half that needs a config to exist at all.
pub fn builtin_rows(overlay: &BTreeMap<String, String>) -> Vec<StepRow> {
    crate::steps::BUILTIN_STEPS
        .iter()
        .zip(crate::steps::COMPILED_BUILTINS.iter())
        .map(|(def, compiled)| {
            StepRow::new(
                def.group.to_string(),
                compiled.template.clone(),
                // The regex that actually runs, as the field's doc says.
                compiled.regex.as_str().to_string(),
                def.kind,
                def.utility,
                None,
                Some(describe(&format!("{:?}", def.id), def.description, overlay).to_string()),
            )
        })
        .collect()
}

/// What the loaded plugins contribute, under their own group names. The
/// group-switch step is built here the same way `Registry::add_use_group_step`
/// builds its pattern: it exists only once a plugin claims a group, so it is
/// not in the step table and would otherwise be undiscoverable.
pub fn plugin_rows(
    mut rows: Vec<StepRow>,
    groups: &[String],
    overlay: &BTreeMap<String, String>,
) -> Vec<StepRow> {
    for row in &mut rows {
        row.source = "plugin";
    }
    for group in groups {
        // `regex::escape`, exactly as `Registry::add_use_group_step` does it: a
        // group named `widget.beta` must list the pattern that actually runs,
        // not one whose dot matches any character.
        let pattern = format!(r#"^I use "(?P<name>[^"]*)" {}$"#, regex::escape(group));
        rows.push(StepRow {
            group: group.clone(),
            // Host-owned text, so it is translated like any builtin. The step
            // has a real `StepId`; it is simply built at startup rather than
            // declared in the table, because it cannot exist until a plugin
            // claims a group.
            description: Some(
                describe(
                    "UsePluginInstance",
                    "switches to another instance of this group, until the scenario ends",
                    overlay,
                )
                .to_string(),
            ),
            // Written out rather than derived: deriving it from the escaped
            // pattern would print `widget\.beta` at the reader.
            template: format!(r#"I use "<name>" {group}"#),
            pattern,
            kind: "action",
            negative: false,
            utility: false,
            sets_vars: None,
            source: "plugin",
            file: None,
            line: None,
            params: None,
            exports: None,
            imports: None,
            requires: None,
            docstring: None,
        });
    }
    rows
}

/// Case-insensitive substring over the template, and over the description when
/// `descriptions` says it reaches the caller — filtering on text nobody can see
/// is worse than not filtering on it at all.
pub fn matches_filter(row: &StepRow, filter: &str, descriptions: bool) -> bool {
    let needle = filter.to_lowercase();
    row.template.to_lowercase().contains(&needle)
        || (descriptions
            && row
                .description
                .as_deref()
                .is_some_and(|text| text.to_lowercase().contains(&needle)))
}

/// Grouped, one step per line, the group name printed once instead of a prefix
/// repeated on every line.
pub fn render(rows: &[StepRow], verbose: bool) -> String {
    let mut by_group: BTreeMap<&str, Vec<&StepRow>> = BTreeMap::new();
    for row in rows {
        by_group.entry(row.group.as_str()).or_default().push(row);
    }
    let mut out = String::new();
    for (group, rows) in by_group {
        out.push_str(group);
        out.push_str(":\n");
        for row in rows {
            out.push_str("  ");
            out.push_str(&row.template);
            if let (Some(file), Some(line)) = (&row.file, row.line) {
                out.push_str(&format!("  {file}:{line}"));
            }
            // Only a negative row is marked: the text form is read by agents,
            // where every character costs.
            if row.negative {
                out.push_str("  [assertion, negative]");
            }
            out.push('\n');
            if verbose && let Some(description) = &row.description {
                out.push_str("    ");
                out.push_str(description);
                out.push('\n');
            }
        }
    }
    out
}

/// A regex pattern rendered as a step template: anchors dropped, every capture
/// group replaced by `<name>`, every other character left exactly as it is.
/// Serves `pattern` steps only; everything else gets its template from
/// `expression::compile`.
///
/// An unnamed group falls back to `<value1>`, `<value2>`, … by position, so a
/// plugin pattern without names degrades instead of breaking the listing.
///
/// A `(?:…)` body is templated recursively, so a named group nested in it
/// renders as `<name>`; the CLOSING paren is found with a depth counter — see
/// `Group::NonCapturing` below.
///
/// ponytail: escaped parentheses are not understood; upgrade path if a plugin
/// pattern ever needs a literal `(`.
pub fn template(pattern: &str) -> String {
    let body = pattern.trim_start_matches('^').trim_end_matches('$');
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    let mut index = 0usize;
    while let Some(start) = rest.find('(') {
        out.push_str(&rest[..start]);
        let mut depth = 0i32;
        let mut end = None;
        for (i, c) in rest[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            // Unbalanced: not a pattern this function can interpret, so hand
            // the remainder back verbatim rather than inventing a parameter.
            out.push_str(&rest[start..]);
            return out;
        };
        let group = &rest[start + 1..start + end];
        match classify(group) {
            Group::Named(name) => out.push_str(&format!("<{name}>")),
            Group::Positional => {
                index += 1;
                out.push_str(&format!("<value{index}>"));
            }
            // `(?:…)` and `(?i)` capture nothing, so they take no argument and
            // must not consume a position — labelling the next real group
            // `<value2>` would misstate the dispatch order a plugin author
            // reads this listing to learn. Its body can itself hold a named
            // group, so it is templated recursively rather than emitted as
            // literal text.
            Group::NonCapturing(text) => out.push_str(&template(text)),
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

enum Group<'a> {
    Named(&'a str),
    Positional,
    /// Whatever of it is literal text: the body of a `(?:…)`, and nothing at
    /// all for an inline flag like `(?i)`.
    NonCapturing(&'a str),
}

fn classify(group: &str) -> Group<'_> {
    let Some(rest) = group.strip_prefix('?') else {
        return Group::Positional;
    };
    if let Some(named) = rest.strip_prefix('P').unwrap_or(rest).strip_prefix('<')
        && let Some((name, _)) = named.split_once('>')
    {
        return Group::Named(name);
    }
    Group::NonCapturing(rest.strip_prefix(':').unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_group_becomes_its_name() {
        assert_eq!(
            template(r#"^the "(?P<name>[^"]*)" request header is "(?P<value>[^"]*)"$"#),
            r#"the "<name>" request header is "<value>""#
        );
    }

    #[test]
    fn an_unnamed_group_falls_back_to_its_position() {
        // A plugin's pattern without names: the listing must degrade, never
        // break.
        assert_eq!(
            template(r#"^I upload "([^"]*)" to "([^"]*)"$"#),
            r#"I upload "<value1>" to "<value2>""#
        );
    }

    #[test]
    fn a_digit_group_and_an_alternation_read_like_the_step() {
        assert_eq!(
            template(r"^the response code is (?P<code>\d+)$"),
            "the response code is <code>"
        );
        assert_eq!(
            template(r#"^I request "(?P<path>[^"]*)" using HTTP (?P<method>GET|POST)$"#),
            r#"I request "<path>" using HTTP <method>"#
        );
    }

    #[test]
    fn a_non_capturing_group_takes_no_argument_position() {
        // A plugin author reads this listing to learn the argument ORDER their
        // dispatch receives. `(?:…)` captures nothing, so counting it would
        // label the one real argument `<value2>` and misstate that contract.
        assert_eq!(
            template(r#"^I upload(?: the)? file "([^"]*)"$"#),
            r#"I upload the? file "<value1>""#
        );
        assert_eq!(template("^(?i)the thing$"), "the thing");
    }

    #[test]
    fn a_pattern_without_groups_keeps_its_trailing_colon() {
        // The colon is what tells a reader the step takes a docstring or table.
        assert_eq!(template("^the request body is:$"), "the request body is:");
    }

    #[test]
    fn every_embedded_locale_parses_and_names_real_steps() {
        // The files are compiled in, so a malformed one is a build-time bug of
        // ours — and a key naming a step that no longer exists is dead weight
        // that will never be printed. Completeness is deliberately NOT checked:
        // falling back to English per step is what lets a translation lag.
        // The one step with a `StepId` that is not in the table: it is built at
        // startup from the loaded plugin groups, because it cannot exist until
        // a plugin claims one. Its text is still the host's, so it translates.
        let mut ids: Vec<String> = crate::steps::BUILTIN_STEPS
            .iter()
            .map(|def| format!("{:?}", def.id))
            .collect();
        // The one step with a `StepId` that is not in the table: it is built at
        // startup from the loaded plugin groups, because it cannot exist until
        // a plugin claims one. Its text is still the host's, so it translates.
        ids.push("UsePluginInstance".to_string());
        for (code, _) in LOCALES {
            let map = translations(code);
            assert!(!map.is_empty(), "locale {code} is empty");
            for key in map.keys() {
                assert!(
                    ids.contains(key),
                    "locale {code} names an unknown step {key:?}"
                );
            }
        }
    }

    #[test]
    fn a_translation_wins_and_a_missing_key_falls_back_to_english() {
        let english = "sets a variable for the current scenario";
        let ru = translations("ru");
        assert_ne!(describe("SetVariable", english, &ru), english);
        assert_eq!(describe("NoSuchStep", english, &ru), english);
        // English is not a file: asking for it means asking for the table.
        assert_eq!(
            describe("SetVariable", english, &translations("en")),
            english
        );
    }

    #[test]
    fn every_builtin_expression_renders_without_leaking_syntax() {
        for row in builtin_rows(&BTreeMap::new()) {
            for leak in ["{", "}", "[^", "\\d", "?P<", "^", "$"] {
                assert!(
                    !row.template.contains(leak),
                    "{:?} still contains {leak:?}",
                    row.template
                );
            }
        }
    }
}
