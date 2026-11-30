use std::fmt;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::store::Document;

/// The format version of a graph without a prefix, and of a copybook.
pub const FORMAT_VERSION: u32 = 1;
/// The format version of a graph with a prefix. An older tg refuses it for its version, asking
/// to be upgraded, rather than for the fields it does not know.
pub const PREFIXED_VERSION: u32 = 2;
/// The format version of a graph with an objective, criteria or a task brief, with or without
/// a prefix.
pub const OBJECTIVE_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub version: u32,
    pub name: String,
    pub created_at: String,
    /// Task IDs follow `<prefix>-NN` when set; `tg add` numbers new tasks with it. Left out of
    /// the file when unset, so graphs without one keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// The highest number a `<prefix>-NN` task has taken, so a removed task's number is never
    /// handed out again. Set exactly when `prefix` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_number: Option<u64>,
    /// What the graph's work is for. Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<String>,
    /// What has to be true for the objective to be met. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<Criterion>,
    pub tasks: Vec<Task>,
    pub decisions: Vec<Decision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// What an agent needs to do the task without asking: goal, context, files, acceptance and
    /// what is out of scope. Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub text: String,
    pub at: String,
    pub by: Option<String>,
    pub status: CriterionStatus,
    /// When it was met or dropped; `None` while open.
    pub closed_at: Option<String>,
    pub closed_by: Option<String>,
    /// What showed it was met, or why it was dropped.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriterionStatus {
    Open,
    Met,
    Dropped,
}

impl CriterionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            CriterionStatus::Open => "open",
            CriterionStatus::Met => "met",
            CriterionStatus::Dropped => "dropped",
        }
    }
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

/// The longest prefix `tg init --prefix` and `tg prefix` take.
pub const PREFIX_MAX: usize = 8;

/// Checks a task ID prefix against `[a-z][a-z0-9]*`, at most [`PREFIX_MAX`] characters.
pub fn validate_prefix(prefix: &str) -> Result<()> {
    let mut chars = prefix.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    let rest_ok = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !(first_ok && rest_ok) || prefix.len() > PREFIX_MAX {
        bail!(
            "invalid prefix {prefix:?}: use up to {PREFIX_MAX} lowercase letters and digits, starting with a letter, such as roll"
        );
    }
    Ok(())
}

/// The task ID numbered `n` under `prefix`: two digits, more past 99 (`roll-01`, `roll-100`).
pub fn numbered_id(prefix: &str, n: u64) -> String {
    format!("{prefix}-{n:02}")
}

/// The number in `id` when it is written exactly as [`numbered_id`] writes it under `prefix`.
fn id_number(prefix: &str, id: &str) -> Option<u64> {
    let digits = id.strip_prefix(prefix)?.strip_prefix('-')?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = digits.parse::<u64>().ok().filter(|n| *n > 0)?;
    (numbered_id(prefix, n) == id).then_some(n)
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
            prefix: None,
            last_number: None,
            objective: None,
            criteria: Vec::new(),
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

    pub fn next_criterion_id(&self) -> String {
        let last = self
            .criteria
            .iter()
            .filter_map(|c| c.id.strip_prefix('C')?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("C{}", last + 1)
    }

    pub fn criterion_mut(&mut self, id: &str) -> Result<&mut Criterion> {
        let name = &self.name;
        self.criteria
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| anyhow!("no criterion {id} in graph {name}"))
    }

    /// The criteria that still count: every one not dropped.
    pub fn live_criteria(&self) -> impl Iterator<Item = &Criterion> {
        self.criteria
            .iter()
            .filter(|c| c.status != CriterionStatus::Dropped)
    }

    /// Whether the objective is met: at least one criterion still counts, and every one that
    /// does is met. Tasks do not decide it; a graph can be done with tasks left unfinished.
    pub fn is_done(&self) -> bool {
        let mut live = self.live_criteria().peekable();
        live.peek().is_some() && live.all(|c| c.status == CriterionStatus::Met)
    }

    /// The highest number taken under `prefix`: the stored counter, or a higher numbered task.
    fn highest_number(&self, prefix: &str) -> u64 {
        let in_tasks = self.tasks.iter().filter_map(|t| id_number(prefix, &t.id));
        in_tasks.chain(self.last_number).max().unwrap_or(0)
    }

    /// Whether `id` is written as a task ID under the graph's prefix, `<prefix>-NN`.
    pub fn is_numbered_id(&self, id: &str) -> bool {
        self.prefix
            .as_deref()
            .is_some_and(|prefix| id_number(prefix, id).is_some())
    }

    /// The number `tg add <title>` would take next under `prefix`; fails once every number
    /// has been taken.
    fn next_number(&self, prefix: &str) -> Result<u64> {
        let highest = self.highest_number(prefix);
        highest.checked_add(1).ok_or_else(|| {
            anyhow!(
                "graph {} has taken every number up to {}, the largest tg can count to",
                self.name,
                numbered_id(prefix, highest)
            )
        })
    }

    /// The ID `tg add <title>` would give the next task, when the graph has a prefix.
    pub fn next_id(&self) -> Result<Option<String>> {
        let Some(prefix) = self.prefix.as_deref() else {
            return Ok(None);
        };
        Ok(Some(numbered_id(prefix, self.next_number(prefix)?)))
    }

    /// Sets the prefix on a graph that has none, counting from the highest task already
    /// numbered under it. Returns whether it changed; the same prefix again changes nothing.
    pub fn set_prefix(&mut self, prefix: &str) -> Result<bool> {
        match self.prefix.as_deref() {
            Some(current) if current == prefix => Ok(false),
            Some(current) => bail!(
                "graph {} already numbers its tasks {current}-NN; a prefix cannot change once set",
                self.name
            ),
            None => {
                self.last_number = Some(self.highest_number(prefix));
                self.prefix = Some(prefix.to_owned());
                self.version = self.version.max(PREFIXED_VERSION);
                Ok(true)
            }
        }
    }

    /// The ID for a new task, and records its number when the graph has a prefix. Without a
    /// prefix, `id` must be given and is taken as it is. With one, `None` takes the next number,
    /// and a given ID must be that next number, as `<prefix>-NN`.
    pub fn claim_id(&mut self, id: Option<&str>) -> Result<String> {
        let Some(prefix) = self.prefix.clone() else {
            let Some(id) = id else {
                bail!(
                    "graph {} has no ID prefix, so a task needs an ID: `tg add <ID> <title>`, or set a prefix with `tg prefix <p>`",
                    self.name
                );
            };
            return Ok(id.to_owned());
        };
        if let Some(id) = id
            && self.find(id).is_some()
        {
            bail!("task {id} already exists in graph {}", self.name);
        }
        let n = self.next_number(&prefix)?;
        let next = numbered_id(&prefix, n);
        if let Some(id) = id
            && id != next
        {
            let Some(given) = id_number(&prefix, id) else {
                bail!(
                    "task IDs in graph {} are {prefix}-NN, numbered by tg ({prefix}-01, {prefix}-02, …), and {id} is not; leave the ID out to take the next, {next}",
                    self.name
                );
            };
            if given < n {
                bail!(
                    "{id} is not above {}, the highest number taken in graph {}: numbers only go up, so none is reused; leave the ID out to take the next, {next}",
                    numbered_id(&prefix, n - 1),
                    self.name
                );
            }
            bail!(
                "{id} would skip numbers in graph {}: tg numbers tasks in order; leave the ID out to take the next, {next}",
                self.name
            );
        }
        if self.find(&next).is_some() {
            bail!("task {next} already exists in graph {}", self.name);
        }
        self.last_number = Some(n);
        Ok(next)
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
    const MAX_VERSION: u32 = OBJECTIVE_VERSION;

    fn name(&self) -> &str {
        &self.name
    }

    /// Puts tasks and their deps in ID order, and marks the format version by what the graph
    /// holds: 3 with an objective, criteria or a task brief, 2 with only a prefix, 1 otherwise,
    /// so a graph keeps its bytes until it uses something an older tg cannot read.
    fn normalise(&mut self) {
        let has_brief = self.tasks.iter().any(|t| t.brief.is_some());
        self.version = if self.objective.is_some() || !self.criteria.is_empty() || has_brief {
            OBJECTIVE_VERSION
        } else if self.prefix.is_some() {
            PREFIXED_VERSION
        } else {
            FORMAT_VERSION
        };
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
            brief: None,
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
    fn prefixes_are_short_lowercase_and_start_with_a_letter() {
        for ok in ["r", "roll", "tg2", "abcdefgh"] {
            assert!(validate_prefix(ok).is_ok(), "{ok}");
        }
        for bad in ["", "Roll", "2tg", "ro-ll", "ro_ll", "abcdefghi", "é"] {
            assert!(validate_prefix(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_the_canonical_spelling_of_a_number_counts() {
        assert_eq!(id_number("roll", "roll-01"), Some(1));
        assert_eq!(id_number("roll", "roll-99"), Some(99));
        assert_eq!(id_number("roll", "roll-100"), Some(100));
        for other in [
            "roll-1",
            "roll-001",
            "roll-00",
            "roll-0100",
            "roll-+1",
            "roll-1a",
            "roll01",
            "rolls-01",
            "ROLL-01",
            "roll-",
        ] {
            assert_eq!(id_number("roll", other), None, "{other}");
        }
    }

    #[test]
    fn timestamps_are_rfc3339_utc_to_the_second() {
        let at = now();
        assert_eq!(at.len(), "2026-01-01T00:00:00Z".len(), "{at}");
        assert!(at.ends_with('Z'), "{at}");
    }
}
