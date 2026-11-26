use std::fmt;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::store::Document;

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub version: u32,
    pub name: String,
    pub created_at: String,
    pub tasks: Vec<Task>,
    pub decisions: Vec<Decision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub state: State,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    pub head: Option<String>,
    pub pr: Option<u64>,
    pub owner: Option<String>,
    pub deps: Vec<String>,
    pub notes: Vec<Note>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub at: String,
    pub by: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub at: String,
    pub by: String,
    pub text: String,
    pub status: DecisionStatus,
    pub tasks: Vec<String>,
    pub ruled_at: Option<String>,
    pub ruled_by: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum State {
    Todo,
    #[value(alias = "in-progress")]
    InProgress,
    Review,
    Blocked,
    Done,
    Dropped,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Todo => "todo",
            State::InProgress => "in_progress",
            State::Review => "review",
            State::Blocked => "blocked",
            State::Done => "done",
            State::Dropped => "dropped",
        }
    }

    /// A finished task no longer holds up the tasks that depend on it.
    pub fn is_finished(self) -> bool {
        matches!(self, State::Done | State::Dropped)
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecisionStatus {
    Ruled,
    LiveDefault,
}

impl DecisionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            DecisionStatus::Ruled => "ruled",
            DecisionStatus::LiveDefault => "live-default",
        }
    }
}

/// Checks a graph name or task ID against `[A-Za-z0-9][A-Za-z0-9_-]*`.
/// Graph names become file names, so this is also what keeps `../x` out of the path.
pub fn validate_name(kind: &str, value: &str) -> Result<()> {
    let mut chars = value.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !(first_ok && rest_ok) {
        bail!(
            "invalid {kind} {value:?}: use letters, digits, '_' and '-', starting with a letter or digit"
        );
    }
    Ok(())
}

pub fn now() -> String {
    OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .expect("zero nanoseconds is always valid")
        .format(&Rfc3339)
        .expect("RFC 3339 formatting of a UTC time cannot fail")
}

impl Graph {
    pub fn new(name: &str) -> Self {
        Graph {
            version: FORMAT_VERSION,
            name: name.to_owned(),
            created_at: now(),
            tasks: Vec::new(),
            decisions: Vec::new(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn task(&self, id: &str) -> Result<&Task> {
        match self.find(id) {
            Some(task) => Ok(task),
            None => bail!("no task {id} in graph {}", self.name),
        }
    }

    pub fn task_mut(&mut self, id: &str) -> Result<&mut Task> {
        let name = &self.name;
        self.tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| anyhow!("no task {id} in graph {name}"))
    }

    /// IDs of the tasks that list `id` as a dependency, sorted.
    pub fn dependents(&self, id: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .tasks
            .iter()
            .filter(|t| t.deps.iter().any(|d| d == id))
            .map(|t| t.id.clone())
            .collect();
        out.sort();
        out
    }

    pub fn next_decision_id(&self) -> String {
        let last = self
            .decisions
            .iter()
            .filter_map(|d| d.id.strip_prefix('D')?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("D{}", last + 1)
    }

    pub fn decision_mut(&mut self, id: &str) -> Result<&mut Decision> {
        let name = &self.name;
        self.decisions
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| anyhow!("no decision {id} in graph {name}"))
    }
}

impl Document for Graph {
    const KIND: &'static str = "graph";
    const SUFFIX: &'static str = "";
    const INIT: &'static str = "tg init";

    fn name(&self) -> &str {
        &self.name
    }

    /// Puts tasks and their deps in ID order.
    fn normalise(&mut self) {
        self.tasks.sort_by(|a, b| a.id.cmp(&b.id));
        for task in &mut self.tasks {
            task.deps.sort();
            task.deps.dedup();
        }
    }
}

impl Task {
    pub fn new(id: &str, title: &str) -> Self {
        let at = now();
        Task {
            id: id.to_owned(),
            title: title.to_owned(),
            state: State::Todo,
            repo: None,
            branch: None,
            worktree: None,
            head: None,
            pr: None,
            owner: None,
            deps: Vec::new(),
            notes: Vec::new(),
            created_at: at.clone(),
            updated_at: at,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_names_matching_the_pattern() {
        for ok in ["a", "A1", "tg-1", "web_2", "9lives"] {
            assert!(validate_name("task ID", ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn rejects_names_outside_the_pattern() {
        for bad in ["", "../x", "..", "a/b", "-a", "_a", "a.json", "a b", "é"] {
            assert!(validate_name("task ID", bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn timestamps_are_rfc3339_utc_to_the_second() {
        let at = now();
        assert_eq!(at.len(), "2026-01-01T00:00:00Z".len(), "{at}");
        assert!(at.ends_with('Z'), "{at}");
    }
}
