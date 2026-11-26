use std::fmt::Write;

use super::check::{Check, Outcome, lines_phrase};
use super::model::Entry;
use crate::render::{one_line, table, truncate};

const TEXT_WIDTH: usize = 40;

pub fn entry_table(entries: &[&Entry]) -> String {
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|e| {
            vec![
                e.id.clone(),
                e.status.to_string(),
                e.audience.as_str().to_owned(),
                e.kind.as_str().to_owned(),
                truncate(&e.text, TEXT_WIDTH),
                e.new_text()
                    .map(|t| truncate(t, TEXT_WIDTH))
                    .unwrap_or_default(),
            ]
        })
        .collect();
    table(
        &["ID", "STATUS", "AUDIENCE", "KIND", "TEXT", "NEW TEXT"],
        &rows,
    )
}

/// `text` with each line after the first indented to `indent` spaces, so wording that spans
/// lines keeps its breaks and stays inside its block.
pub fn indented(text: &str, indent: usize) -> String {
    let pad = " ".repeat(indent);
    text.lines().collect::<Vec<_>>().join(&format!("\n{pad}"))
}

pub fn entry_detail(entry: &Entry) -> String {
    let mut out = format!("{}  {}\n", entry.id, entry.status);
    let mut field = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = writeln!(out, "  {label:<11}{}", indented(&value, 13));
        }
    };
    field("text", Some(entry.text.clone()));
    field("file", Some(entry.file.clone()));
    field("kind", Some(entry.kind.as_str().to_owned()));
    field("audience", Some(entry.audience.as_str().to_owned()));
    field("task", entry.task.clone());
    field(
        "approved",
        entry.approved.map(|n| match &entry.approved_by {
            Some(by) => format!("proposal {n} by {}", one_line(by)),
            None => format!("proposal {n}"),
        }),
    );
    field("kept by", entry.kept_by.as_deref().map(one_line));
    field(
        "applied",
        entry
            .applied_sha
            .as_deref()
            .map(|sha| match &entry.applied_at {
                Some(at) => format!("{} at {at}", one_line(sha)),
                None => one_line(sha),
            }),
    );
    field("created", Some(entry.created_at.clone()));
    field("updated", Some(entry.updated_at.clone()));
    if !entry.proposals.is_empty() {
        out.push_str("  proposals\n");
        for p in &entry.proposals {
            let mark = if entry.approved == Some(p.n) {
                "*"
            } else {
                " "
            };
            let _ = writeln!(
                out,
                "    {}{mark} {} {}: {}",
                p.n,
                p.at,
                one_line(&p.by),
                indented(&p.text, 8)
            );
            if let Some(note) = &p.note {
                let _ = writeln!(out, "        note: {}", one_line(note));
            }
        }
    }
    if !entry.notes.is_empty() {
        out.push_str("  notes\n");
        for note in &entry.notes {
            let by = note
                .by
                .as_deref()
                .map(|b| format!(" {}", one_line(b)))
                .unwrap_or_default();
            let _ = writeln!(out, "    {}{by}: {}", note.at, one_line(&note.text));
        }
    }
    out.pop();
    out
}

/// One cell's worth: the outcome, the lines it was found on, and where else it turned up.
pub fn check_summary(check: &Check) -> String {
    let mut out = match check.result {
        Outcome::Found => format!("found ({})", lines_phrase(&check.lines)),
        Outcome::Multiple => format!("multiple({}): {}", check.count, lines_phrase(&check.lines)),
        Outcome::Missing => "missing".to_owned(),
    };
    if let Some(candidates) = check
        .candidates
        .as_ref()
        .filter(|_| check.result == Outcome::Missing)
    {
        if candidates.is_empty() {
            out.push_str("; not elsewhere in the repo");
        } else {
            let places: Vec<String> = candidates
                .iter()
                .map(|c| format!("{}:{}", c.file, c.line))
                .collect();
            let _ = write!(out, "; candidates {}", places.join(", "));
        }
    }
    if let Some(error) = &check.error {
        let _ = write!(out, " ({})", one_line(error));
    }
    out
}

pub fn check_table(checked: &[(&Entry, Check)]) -> String {
    let rows: Vec<Vec<String>> = checked
        .iter()
        .map(|(e, c)| vec![e.id.clone(), one_line(&e.file), check_summary(c)])
        .collect();
    table(&["ID", "FILE", "RESULT"], &rows)
}

/// An approved entry with its new wording and the checks of its current and new text.
pub struct PendingItem<'a> {
    pub entry: &'a Entry,
    pub new_text: &'a str,
    pub check: Check,
    pub new_check: Check,
}

/// Each approved entry as a block holding its full current and new wording.
pub fn pending(items: &[PendingItem]) -> String {
    let blocks: Vec<String> = items
        .iter()
        .map(|item| {
            format!(
                "{}  {}  {}\n  new: {}\n  text  {}\n  new   {}",
                item.entry.id,
                one_line(&item.entry.file),
                check_summary(&item.check),
                check_summary(&item.new_check),
                indented(&item.entry.text, 8),
                indented(item.new_text, 8)
            )
        })
        .collect();
    blocks.join("\n\n")
}
