//! The `:LINE` and `:LINE#ROW` a path argument can end in.

use std::path::{Path, PathBuf};

/// One `:LINE` or `:LINE#ROW` a path argument ended in (see `split_line_selection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSel {
    Line(usize),
    /// A report id: the outline on `.0`, its example `.1` (0-based, across its blocks).
    Row(usize, usize),
}

/// Splits `path:LINE[:LINE…]` / `path:LINE#ROW` into the file and what it selects.
/// Only a trailing `:<digits>` counts, and only when what comes before it is an
/// existing file: an argument that exists as written (a path with a colon in its
/// name, `C:\suite\a.feature`) is never split. A path that is no file stays
/// whole, so `discover` reports it as it always did.
pub fn split_line_selection(arg: &Path) -> (PathBuf, Vec<LineSel>) {
    let whole = || (arg.to_path_buf(), Vec::new());
    let Some(text) = arg.to_str() else {
        return whole();
    };
    if arg.exists() {
        return whole();
    }
    // The longest file name first: `a:1.feature:3` is the file `a:1.feature`.
    for (at, _) in text.match_indices(':').rev() {
        let (head, tail) = text.split_at(at);
        if let Some(sels) = parse_line_sels(tail).filter(|_| Path::new(head).is_file()) {
            return (PathBuf::from(head), sels);
        }
    }
    whole()
}

fn parse_line_sels(tail: &str) -> Option<Vec<LineSel>> {
    // `str::parse` takes a leading `+`; a line number is digits only.
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    tail.strip_prefix(':')?
        .split(':')
        .map(|part| match part.split_once('#') {
            None => number(part).map(LineSel::Line),
            Some((line, row)) => Some(LineSel::Row(number(line)?, number(row)?)),
        })
        .collect()
}
