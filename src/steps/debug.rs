use crate::failure::StepError;
use crate::world::World;

#[expect(
    clippy::unnecessary_wraps,
    reason = "step functions share one signature"
)]
pub fn debug_on(w: &mut World) -> Result<(), StepError> {
    w.debug = true;
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "step functions share one signature"
)]
pub fn debug_off(w: &mut World) -> Result<(), StepError> {
    w.debug = false;
    Ok(())
}

/// What a debug step shows: to stderr as it always did, and to the event
/// stream as evidence of the step that printed it (`Trace::printed`).
fn show(w: &World, text: &str) {
    debug_eprintln!(w, "{text}");
    w.trace.printed(&w.artifacts, text);
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a dispatch arm returns a `Result`, like its siblings"
)]
pub fn show_all_variables(w: &World) -> Result<(), String> {
    let mut lines = vec!["=== All variables ===".to_string()];
    for (name, value) in w.vars.all_vars() {
        lines.push(format!("{name}: {}", w.redactor.shown(&name, &value)));
    }
    show(w, &lines.join("\n"));
    Ok(())
}

pub fn show_variable(w: &World, name: &str) -> Result<(), String> {
    match w.vars.get(name) {
        Some(v) => {
            show(w, &format!("{name}: {}", w.redactor.shown(name, v)));
            Ok(())
        }
        None => Err(format!("variable not found: {name}")),
    }
}

fn headers_table(headers: &[(String, String)]) -> String {
    let width = headers
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);
    headers
        .iter()
        .map(|(k, v)| format!("{k:width$} : {v}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rows as a `| a | b |` grid, each column padded to its longest cell.
// ponytail: width is `chars().count()`, so East Asian wide glyphs and emoji
// misalign; reach for `unicode-width` if a suite ever prints those.
fn grid(rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = (0..rows.first().map_or(0, Vec::len))
        .map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0))
        .collect();
    rows.iter()
        .map(|r| {
            let cells: Vec<String> = r
                .iter()
                .zip(&widths)
                .map(|(cell, &width)| format!("{cell:width$}"))
                .collect();
            format!("| {} |", cells.join(" | "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn print_table(w: &World, table: Option<&Vec<Vec<String>>>) -> Result<(), String> {
    let rows = table.ok_or("step `Print table:` requires a table")?;
    show(w, &grid(rows));
    Ok(())
}

/// Naive tag-by-tag line breaking for XML/HTML with nesting-based indentation.
/// It does not really parse the syntax (a text node containing `<` would
/// distort the result) — good enough for debug printing; a real
/// parse is only needed for structured selection (see `markup::select`).
fn beautify_markup(raw: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;
    for chunk in raw.split('<').filter(|s| !s.is_empty()) {
        let Some(gt) = chunk.find('>') else {
            out.push_str(&"  ".repeat(depth));
            out.push('<');
            out.push_str(chunk);
            out.push('\n');
            continue;
        };
        let (tag_body, text) = chunk.split_at(gt + 1);
        let tag = format!("<{tag_body}");
        let is_closing = tag.starts_with("</");
        let is_self_closing = tag.ends_with("/>") || tag.starts_with("<?") || tag.starts_with("<!");
        if is_closing && depth > 0 {
            depth -= 1;
        }
        out.push_str(&"  ".repeat(depth));
        out.push_str(&tag);
        out.push('\n');
        if !is_closing && !is_self_closing {
            depth += 1;
        }
        let text = text.trim();
        if !text.is_empty() {
            out.push_str(&"  ".repeat(depth));
            out.push_str(text);
            out.push('\n');
        }
    }
    out
}

static SYNTAX_SET: std::sync::LazyLock<syntect::parsing::SyntaxSet> =
    std::sync::LazyLock::new(syntect::parsing::SyntaxSet::load_defaults_newlines);
static THEME_SET: std::sync::LazyLock<syntect::highlighting::ThemeSet> =
    std::sync::LazyLock::new(syntect::highlighting::ThemeSet::load_defaults);

/// Syntax highlighting via ANSI codes. Only enabled when stderr is a terminal;
/// when redirected to a file/log (CI), escape codes are unwanted — they'd corrupt the output.
fn highlight(code: &str, extension: &str) -> String {
    use std::io::IsTerminal;
    highlight_inner(code, extension, std::io::stderr().is_terminal())
}

fn highlight_inner(code: &str, extension: &str, colorize: bool) -> String {
    if !colorize {
        return code.to_string();
    }
    let syntax = SYNTAX_SET
        .find_syntax_by_extension(extension)
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());
    let theme = &THEME_SET.themes["base16-ocean.dark"];
    let mut h = syntect::easy::HighlightLines::new(syntax, theme);
    let mut out = String::new();
    for line in syntect::util::LinesWithEndings::from(code) {
        match h.highlight_line(line, &SYNTAX_SET) {
            Ok(ranges) => out.push_str(&syntect::util::as_24_bit_terminal_escaped(
                &ranges[..],
                false,
            )),
            Err(_) => out.push_str(line),
        }
    }
    out.push_str("\x1b[0m");
    out
}

/// A text as the debug prints show it. `json` is expected pretty-printed
/// already and is masked by position and by value; `xml` and `html` are masked
/// by value, then beautified; any other syntax is masked by value and kept as
/// is. Masked before highlighting: colour codes may split what a masked value
/// would otherwise match whole.
pub(crate) fn render_text(
    redactor: &crate::privacy::Redactor,
    syntax: Option<&str>,
    text: &str,
) -> String {
    match syntax {
        Some("json") => highlight(&redactor.mask_json(text), "json"),
        Some(markup @ ("xml" | "html")) => {
            highlight(&beautify_markup(&redactor.mask(text)), markup)
        }
        _ => redactor.mask(text),
    }
}

/// A title line and the headers under it, aligned; a name listed as
/// sensitive shows `***` whatever the value's length.
pub(crate) fn render_headers(
    redactor: &crate::privacy::Redactor,
    title: &str,
    headers: &[(String, String)],
    sensitive_headers: &[String],
) -> String {
    let shown: Vec<_> = headers
        .iter()
        .map(|(name, value)| {
            let value = crate::diagnostic::shown_header(sensitive_headers, name, value, redactor);
            (name.clone(), value)
        })
        .collect();
    format!("{title}\n{}", headers_table(&shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_table_aligns_names_to_the_longest_one() {
        let headers = vec![
            ("x-trace".to_string(), "abc".to_string()),
            ("content-type".to_string(), "application/json".to_string()),
        ];
        let table = headers_table(&headers);
        assert_eq!(table, "x-trace      : abc\ncontent-type : application/json");
    }

    #[test]
    fn grid_pads_every_column_to_its_longest_value_counted_in_chars() {
        let rows = vec![
            vec!["order".to_string(), "статус".to_string()],
            vec!["ord-7f3a91".to_string(), "оплачен".to_string()],
            vec!["ord-1".to_string(), String::new()],
        ];
        assert_eq!(
            grid(&rows),
            "| order      | статус  |\n| ord-7f3a91 | оплачен |\n| ord-1      |         |"
        );
    }

    #[test]
    fn headers_table_of_no_headers_is_empty() {
        assert_eq!(headers_table(&[]), "");
    }

    #[test]
    fn beautify_markup_indents_nested_elements_and_text() {
        let out = beautify_markup("<root><name>Acme</name></root>");
        assert_eq!(out, "<root>\n  <name>\n    Acme\n  </name>\n</root>\n");
    }

    #[test]
    fn beautify_markup_handles_self_closing_and_attributes() {
        let out = beautify_markup(r#"<root><br/><img src="x.png"/></root>"#);
        assert_eq!(out, "<root>\n  <br/>\n  <img src=\"x.png\"/>\n</root>\n");
    }

    #[test]
    fn highlight_wraps_code_in_ansi_escapes_when_colorize_is_on() {
        let out = highlight_inner("{\"a\": 1}", "json", true);
        assert!(
            out.contains('\u{1b}'),
            "highlighted output should contain an ANSI escape: {out:?}"
        );
        assert!(
            out.len() > "{\"a\": 1}".len(),
            "highlighting should add escape bytes"
        );
    }

    #[test]
    fn highlight_falls_back_to_plain_text_for_an_unknown_extension() {
        // Does not panic or fail — simply no highlighting.
        let out = highlight_inner("hello", "not-a-real-extension", true);
        assert!(out.contains("hello"));
    }

    #[test]
    fn highlight_returns_code_unmodified_when_colorize_is_off() {
        let out = highlight_inner("{\"a\": 1}", "json", false);
        assert_eq!(out, "{\"a\": 1}");
    }
}
