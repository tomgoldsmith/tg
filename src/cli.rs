use clap::{Parser, Subcommand};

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
}
