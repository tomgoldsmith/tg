use std::fmt::Write;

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
