use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::copy::model::{Audience, Kind, Status};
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
    Init {
        name: String,
        /// Number tasks <PREFIX>-01, <PREFIX>-02, …: lowercase letters and digits, starting
        /// with a letter
        #[arg(long)]
        prefix: Option<String>,
    },

    /// Number a graph's tasks <PREFIX>-01, <PREFIX>-02, …; refused once it has a prefix
    Prefix {
        /// Up to 8 lowercase letters and digits, starting with a letter, such as roll. Tasks
        /// already numbered <PREFIX>-NN keep their IDs and the count goes on from the highest
        prefix: String,
    },

    /// List the graphs in $TG_HOME
    Graphs,

    /// Add a task. With one argument, it is the title and the task takes the graph's next
    /// <prefix>-NN ID; with two, the first is the ID
    #[command(
        override_usage = "tg add [OPTIONS] [ID] <TITLE>",
        after_help = "Examples:\n  tg add \"Schema migration\"            # takes the next ID, such as roll-03\n  tg add roll-03 \"Schema migration\"    # the same, ID given\n  tg add A \"Schema migration\"          # a graph with no prefix"
    )]
    Add {
        /// The title; or the ID, when a title follows it
        #[arg(value_name = "TITLE")]
        first: String,
        /// The title, when the first argument is the ID
        #[arg(hide = true)]
        second: Option<String>,
        /// What an agent needs to do the task: goal, context, files, acceptance, out of scope
        #[arg(long, conflicts_with = "brief_file")]
        brief: Option<String>,
        /// Read the brief from a file; - reads it from stdin
        #[arg(long, value_name = "PATH")]
        brief_file: Option<String>,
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

    /// Set what the graph's work is for, replacing any objective it has
    Objective { text: String },

    /// Add, sign off, drop or reopen the criteria that say the objective is met
    Criterion {
        #[command(subcommand)]
        action: CriterionAction,
    },

    /// The objective, its criteria and whether the graph is done
    Status,

    /// Browse a graph, a copybook or both in a read-only terminal viewer that reloads as the files change
    View {
        /// Copybook to show in a Copy tab; stored at $TG_HOME/<book>.copy.json. Defaults to
        /// TG_BOOK, which is skipped with a note when it names no book
        #[arg(long)]
        book: Option<String>,
    },

    /// Install the tg-orchestrate Claude Code skill that ships with this tg
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },

    /// Stage changes to user-facing wording in a per-project copybook
    Copy {
        /// Copybook to work on; stored at $TG_HOME/<book>.copy.json
        #[arg(long, global = true, env = "TG_BOOK")]
        book: Option<String>,

        #[command(subcommand)]
        action: CopyCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum CopyCommand {
    /// Create a copybook for the repo at --root
    Init {
        name: String,
        /// The project repo every entry's file is relative to; defaults to the current directory
        #[arg(long, value_name = "PATH")]
        root: Option<String>,
    },

    /// List the copybooks in $TG_HOME
    Books,

    /// Capture a string as it is in the code now
    Add {
        id: String,
        text: String,
        /// The file that holds it, relative to the book's root
        #[arg(long)]
        file: String,
        #[arg(long, value_enum)]
        kind: Kind,
        #[arg(long, value_enum)]
        audience: Audience,
        /// The task the string belongs to
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },

    /// Change an entry's fields when the code changed underneath it
    Set {
        id: String,
        #[command(flatten)]
        changes: EntryChanges,
    },

    /// Propose new wording for an entry
    Propose {
        id: String,
        text: String,
        /// Who proposes it
        #[arg(long)]
        by: String,
        #[arg(long)]
        note: Option<String>,
        /// Propose it even though its placeholders differ from the current text's
        #[arg(long)]
        force: bool,
    },

    /// Approve a proposal; the latest one unless --proposal says otherwise
    Approve {
        id: String,
        /// Who approves it
        #[arg(long)]
        by: String,
        #[arg(long, value_name = "N")]
        proposal: Option<u32>,
        /// Approve it even though its placeholders differ from the current text's
        #[arg(long)]
        force: bool,
    },

    /// Keep the current wording
    Keep {
        id: String,
        /// Who decided to keep it
        #[arg(long)]
        by: String,
    },

    /// Take an approved or kept entry back to proposed, or to draft without proposals
    Reopen { id: String },

    /// Append a note to an entry
    Note {
        id: String,
        text: String,
        #[arg(long)]
        by: Option<String>,
    },

    /// List entries
    List {
        /// Only entries with this status; repeat for several
        #[arg(long = "status", value_name = "STATUS")]
        statuses: Vec<Status>,
        #[arg(long)]
        audience: Option<Audience>,
        #[arg(long)]
        kind: Option<Kind>,
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        file: Option<String>,
    },

    /// Everything about one entry, including every proposal
    Show { id: String },

    /// Look for each entry's current text in its file
    Check {
        /// Entries to check; every entry not yet applied when none are given
        ids: Vec<String>,
        /// Read files from this directory instead of the book's root; by default, the same place
        /// in the git worktree holding the current directory when it belongs to the book's repo
        #[arg(long, value_name = "PATH", env = "TG_COPY_ROOT")]
        root: Option<String>,
    },

    /// Approved entries with their new text: the worklist for applying them
    Pending {
        /// Read files from this directory instead of the book's root; by default, the same place
        /// in the git worktree holding the current directory when it belongs to the book's repo
        #[arg(long, value_name = "PATH", env = "TG_COPY_ROOT")]
        root: Option<String>,
    },

    /// Record that an approved entry's new text is in the code
    Applied {
        id: String,
        /// The commit that changed the code
        #[arg(long)]
        sha: String,
        /// Record it even though the file does not show the change
        #[arg(long)]
        force: bool,
        /// Read files from this directory instead of the book's root; by default, the same place
        /// in the git worktree holding the current directory when it belongs to the book's repo
        #[arg(long, value_name = "PATH", env = "TG_COPY_ROOT")]
        root: Option<String>,
    },

    /// Remove an entry
    Rm { id: String },
}

#[derive(Debug, Args)]
pub struct EntryChanges {
    #[arg(long)]
    pub text: Option<String>,
    #[arg(long)]
    pub file: Option<String>,
    #[arg(long)]
    pub kind: Option<Kind>,
    #[arg(long)]
    pub audience: Option<Audience>,
    #[arg(long)]
    pub task: Option<String>,
    /// Unset an optional field
    #[arg(long, value_name = "FIELD")]
    pub clear: Vec<EntryField>,
    /// Keep the approval even though the new text's placeholders differ from the approved proposal's
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EntryField {
    Task,
}

#[derive(Debug, Args)]
pub struct Changes {
    #[arg(long)]
    pub state: Option<State>,
    #[arg(long)]
    pub title: Option<String>,
    /// Replace the brief
    #[arg(long, conflicts_with = "brief_file")]
    pub brief: Option<String>,
    /// Replace the brief with a file's contents; - reads it from stdin
    #[arg(long, value_name = "PATH")]
    pub brief_file: Option<String>,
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
pub enum SkillAction {
    /// Write the skill to <DIR>/tg-orchestrate
    Install {
        /// Skills directory; defaults to $CLAUDE_CONFIG_DIR/skills, else ~/.claude/skills
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
        /// Replace what is already there
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum CriterionAction {
    /// Add a criterion, numbered C1, C2, …
    Add {
        text: String,
        /// Who added it
        #[arg(long)]
        by: Option<String>,
    },
    /// Sign a criterion off as met
    Met {
        id: String,
        /// Who signed it off
        #[arg(long)]
        by: String,
        /// What shows it is met, such as a PR, a test run or a check on staging
        #[arg(long)]
        evidence: Option<String>,
    },
    /// Stop a criterion counting towards done; it keeps its ID
    Drop {
        id: String,
        /// Who dropped it
        #[arg(long)]
        by: String,
        /// Why it no longer counts
        #[arg(long)]
        reason: String,
    },
    /// Take a met or dropped criterion back to open
    Reopen { id: String },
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
    Brief,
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
            Field::Brief => "brief",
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
