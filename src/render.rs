use std::fmt::Write;

use crate::model::{CriterionStatus, Decision, Graph, Task};
use crate::ops::Hold;

const TITLE_WIDTH: usize = 48;
const SHORT_HEAD: usize = 7;

pub fn short_head(head: &str) -> &str {
    match head.char_indices().nth(SHORT_HEAD) {
        Some((i, _)) => &head[..i],
        None => head,
    }
}

/// `text` with each line break replaced by a space, so one value keeps to one line of a table.
pub(crate) fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

pub(crate) fn truncate(text: &str, width: usize) -> String {
    let text = one_line(text);
    if text.chars().count() <= width {
        return text;
    }
    let mut out: String = text.chars().take(width - 1).collect();
    out.push('…');
    out
}

/// Left-aligned columns separated by two spaces, with no trailing padding.
pub fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = header.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let header_row: Vec<String> = header.iter().map(|h| (*h).to_owned()).collect();
    let mut out = String::new();
    for row in std::iter::once(&header_row).chain(rows) {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                line.push_str("  ");
            }
            let pad = widths[i] - cell.chars().count();
            line.push_str(cell);
            line.extend(std::iter::repeat_n(' ', pad));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.pop();
    out
}

pub fn task_table(tasks: &[&Task]) -> String {
    let rows: Vec<Vec<String>> = tasks
        .iter()
        .map(|t| {
            vec![
                t.id.clone(),
                t.state.to_string(),
                truncate(&t.title, TITLE_WIDTH),
                t.deps.join(","),
                t.branch.as_deref().map(one_line).unwrap_or_default(),
                t.head
                    .as_deref()
                    .map(|h| one_line(short_head(h)))
                    .unwrap_or_default(),
                t.pr.map(|n| format!("#{n}")).unwrap_or_default(),
            ]
        })
        .collect();
    table(
        &["ID", "STATE", "TITLE", "DEPS", "BRANCH", "HEAD", "PR"],
        &rows,
    )
}

pub fn blocked_table(blocked: &[(&Task, Vec<Hold>)]) -> String {
    let rows: Vec<Vec<String>> = blocked
        .iter()
        .map(|(task, holds)| {
            let waiting = if holds.is_empty() {
                format!("state: {}", task.state)
            } else {
                let holds: Vec<String> = holds
                    .iter()
                    .map(|hold| match hold {
                        Hold::Unfinished(dep) => format!("{} ({})", dep.id, dep.state),
                        Hold::Missing(id) => format!("{id} (missing)"),
                    })
                    .collect();
                holds.join(", ")
            };
            vec![
                task.id.clone(),
                task.state.to_string(),
                truncate(&task.title, TITLE_WIDTH),
                waiting,
            ]
        })
        .collect();
    table(&["ID", "STATE", "TITLE", "WAITING ON"], &rows)
}

pub fn decision_table(decisions: &[Decision]) -> String {
    let rows: Vec<Vec<String>> = decisions
        .iter()
        .map(|d| {
            let by = match &d.ruled_by {
                Some(ruler) => format!("{}, ruled by {}", one_line(&d.by), one_line(ruler)),
                None => one_line(&d.by),
            };
            vec![
                d.id.clone(),
                d.status.as_str().to_owned(),
                by,
                d.tasks.join(","),
                one_line(&d.text),
            ]
        })
        .collect();
    table(&["ID", "STATUS", "BY", "TASKS", "TEXT"], &rows)
}

pub fn task_detail(graph: &Graph, task: &Task) -> String {
    let mut out = format!("{}  {}\n", task.id, one_line(&task.title));
    let mut field = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = writeln!(out, "  {label:<11}{value}");
        }
    };
    field("state", Some(task.state.to_string()));
    field("owner", task.owner.as_deref().map(one_line));
    field("repo", task.repo.as_deref().map(one_line));
    field("branch", task.branch.as_deref().map(one_line));
    field("worktree", task.worktree.as_deref().map(one_line));
    field("head", task.head.as_deref().map(one_line));
    field("pr", task.pr.map(|n| format!("#{n}")));
    let deps: Vec<String> = task
        .deps
        .iter()
        .map(|d| match graph.find(d) {
            Some(dep) => format!("{d} ({})", dep.state),
            None => format!("{d} (missing)"),
        })
        .collect();
    field("deps", (!deps.is_empty()).then(|| deps.join(", ")));
    let dependents = graph.dependents(&task.id);
    field(
        "dependents",
        (!dependents.is_empty()).then(|| dependents.join(", ")),
    );
    field("created", Some(task.created_at.clone()));
    field("updated", Some(task.updated_at.clone()));
    if let Some(brief) = &task.brief {
        out.push_str("  brief\n");
        for line in brief.lines() {
            let _ = writeln!(out, "    {line}");
        }
    }
    if !task.notes.is_empty() {
        out.push_str("  notes\n");
        for note in &task.notes {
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

/// The objective, one line per criterion, and a last line that says whether the graph is done.
pub fn status(graph: &Graph) -> String {
    let mut out = match &graph.objective {
        Some(objective) => format!("{}: {}\n", graph.name, one_line(objective)),
        None => format!(
            "{}: no objective; set one with `tg objective <text>`\n",
            graph.name
        ),
    };
    if !graph.criteria.is_empty() {
        let rows: Vec<Vec<String>> = graph
            .criteria
            .iter()
            .map(|c| {
                let closed = match (&c.closed_by, &c.note) {
                    (Some(by), Some(note)) => format!("{}: {}", one_line(by), one_line(note)),
                    (Some(by), None) => one_line(by),
                    (None, _) => String::new(),
                };
                vec![
                    c.id.clone(),
                    c.status.as_str().to_owned(),
                    one_line(&c.text),
                    closed,
                ]
            })
            .collect();
        for line in table(&["ID", "STATUS", "CRITERION", "SIGNED OFF"], &rows).lines() {
            let _ = writeln!(out, "  {line}");
        }
    }
    let unfinished = graph
        .tasks
        .iter()
        .filter(|t| !t.state.is_finished())
        .count();
    let open = graph
        .criteria
        .iter()
        .filter(|c| c.status == CriterionStatus::Open)
        .count();
    let live = graph.live_criteria().count();
    let tasks = match unfinished {
        0 => String::new(),
        1 => "; 1 task unfinished".to_owned(),
        n => format!("; {n} tasks unfinished"),
    };
    if graph.is_done() {
        let _ = write!(out, "done: every criterion is met{tasks}");
    } else if live == 0 {
        let _ = write!(
            out,
            "not done: no criteria to meet; add one with `tg criterion add <text>`{tasks}"
        );
    } else {
        let _ = write!(out, "not done: {open} of {live} criteria open{tasks}");
    }
    out
}
