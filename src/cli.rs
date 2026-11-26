use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::model::State;

/// A durable task graph for coordinating work across agents and repos.
#[derive(Debug, Parser)]
#[command(name = "tg", version)]
pub struct Cli {
    /// Graph to work on; stored at $TG_HOME/<graph>.json
    #[arg(long, global = true, env = "TG_GRAPH")]
    pub graph: Option<String>,

    /// Print a JSON value to stdout instead of the human output
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a graph
    Init { name: String },

    /// List the graphs in $TG_HOME
    Graphs,

    /// Add a task
    Add {
        id: String,
        title: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        worktree: Option<String>,
        #[arg(long)]
        owner: Option<String>,
        /// A task this one waits for; repeat for several
        #[arg(long = "dep", value_name = "ID")]
        deps: Vec<String>,
    },

    /// List tasks
    List {
        /// Only tasks in this state; repeat for several
        #[arg(long = "state", value_name = "STATE")]
        states: Vec<State>,
        #[arg(long)]
        repo: Option<String>,
    },

    /// Everything about one task, including the tasks that depend on it
    Show { id: String },

    /// Change a task's fields; only the ones given change
    Set {
        id: String,
        #[command(flatten)]
        changes: Changes,
    },

    /// Add or remove a dependency
    Dep {
        #[command(subcommand)]
        action: DepAction,
    },

    /// Remove a task
    Rm {
        id: String,
        /// Also remove the edges from tasks that depend on it
        #[arg(long)]
        force: bool,
    },

    /// Append a note to a task
    Note {
        id: String,
        text: String,
        #[arg(long)]
        by: Option<String>,
    },

    /// Tasks in todo whose deps are all done or dropped
    Ready,

    /// Unfinished tasks in blocked, or waiting on a dep that is unfinished or missing
    Blocked,

    /// Print the graph as Mermaid or Graphviz dot
    Graph {
        #[arg(long, value_enum, default_value_t = GraphFormat::Mermaid)]
        format: GraphFormat,
    },

    /// Record a decision
    Decide {
        text: String,
        /// Who made it
        #[arg(long)]
        by: String,
        /// Record it as a live default that stands until someone rules on it
        #[arg(long)]
        default: bool,
        /// A task the decision affects; repeat for several
        #[arg(long = "task", value_name = "ID")]
        tasks: Vec<String>,
    },

    /// List decisions
    Decisions,

    /// Turn a live default into a ruling
    Rule {
        id: String,
        /// Who ruled
        #[arg(long)]
        by: String,
    },

    /// Browse the graph in a read-only terminal viewer that reloads as the file changes
    View,
}

#[derive(Debug, Args)]
pub struct Changes {
    #[arg(long)]
    pub state: Option<State>,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub repo: Option<String>,
    #[arg(long)]
    pub branch: Option<String>,
    #[arg(long)]
    pub worktree: Option<String>,
    #[arg(long)]
    pub head: Option<String>,
    #[arg(long)]
    pub pr: Option<u64>,
    #[arg(long)]
    pub owner: Option<String>,
    /// Unset an optional field; repeat for several
    #[arg(long, value_name = "FIELD")]
    pub clear: Vec<Field>,
}

#[derive(Debug, Subcommand)]
pub enum DepAction {
    /// Make ID wait for DEP; refuses a cycle
    Add { id: String, dep: String },
    /// Stop ID waiting for DEP
    Rm { id: String, dep: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Field {
    Repo,
    Branch,
    Worktree,
    Head,
    Pr,
    Owner,
}

impl Field {
    pub fn as_str(self) -> &'static str {
        match self {
            Field::Repo => "repo",
            Field::Branch => "branch",
            Field::Worktree => "worktree",
            Field::Head => "head",
            Field::Pr => "pr",
            Field::Owner => "owner",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphFormat {
    Mermaid,
    Dot,
}
