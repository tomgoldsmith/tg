pub mod cli;
pub mod model;
mod render;
pub mod store;

use anyhow::{Result, bail};
use serde_json::{Value, json};

use cli::{Cli, Command};
use model::{Graph, Task, validate_name};
use store::Store;

/// What a command prints: `json` under `--json`, `human` otherwise.
pub struct Output {
    pub json: Value,
    pub human: String,
}

impl Output {
    fn new(json: Value, human: impl Into<String>) -> Self {
        Output {
            json,
            human: human.into(),
        }
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("model types always serialize")
}

fn task_json(graph: &Graph, task: &Task) -> Value {
    let mut value = to_json(task);
    value["dependents"] = json!(graph.dependents(&task.id));
    value
}

fn selected_graph(graph: Option<String>) -> Result<String> {
    let Some(name) = graph.filter(|g| !g.is_empty()) else {
        bail!("no graph selected: pass --graph <name> or set TG_GRAPH");
    };
    validate_name("graph name", &name)?;
    Ok(name)
}

pub fn run(cli: Cli) -> Result<Output> {
    let store = Store::from_env()?;
    match cli.command {
        Command::Init { name } => {
            validate_name("graph name", &name)?;
            let graph = Graph::new(&name);
            store.create(&graph)?;
            let path = store.graph_path(&name);
            Ok(Output::new(
                to_json(&graph),
                format!("created graph {name} at {}", path.display()),
            ))
        }
        Command::Graphs => {
            let names = store.list()?;
            let human = if names.is_empty() {
                format!("no graphs in {}", store.dir().display())
            } else {
                names.join("\n")
            };
            Ok(Output::new(json!(names), human))
        }
        command => {
            let name = selected_graph(cli.graph)?;
            run_on_graph(&store, &name, command)
        }
    }
}

fn run_on_graph(store: &Store, name: &str, command: Command) -> Result<Output> {
    match command {
        Command::Init { .. } | Command::Graphs => unreachable!("handled without a graph"),
        Command::Add {
            id,
            title,
            repo,
            branch,
            worktree,
            owner,
            deps,
        } => {
            validate_name("task ID", &id)?;
            let task = store.update(name, |graph| {
                if graph.find(&id).is_some() {
                    bail!("task {id} already exists in graph {name}");
                }
                if let Some(dep) = deps.iter().find(|d| graph.find(d).is_none()) {
                    bail!("cannot add {id}: dependency {dep} is not a task in graph {name}");
                }
                let mut task = Task::new(&id, &title);
                task.repo = repo;
                task.branch = branch;
                task.worktree = worktree;
                task.owner = owner;
                task.deps = deps;
                task.deps.sort();
                task.deps.dedup();
                graph.tasks.push(task.clone());
                Ok(task)
            })?;
            Ok(Output::new(to_json(&task), format!("added {id}")))
        }
        Command::List { states, repo } => {
            let graph = store.read(name)?;
            let tasks: Vec<&Task> = graph
                .tasks
                .iter()
                .filter(|t| states.is_empty() || states.contains(&t.state))
                .filter(|t| repo.is_none() || t.repo == repo)
                .collect();
            let human = if tasks.is_empty() {
                "no tasks".to_owned()
            } else {
                render::task_table(&tasks)
            };
            Ok(Output::new(to_json(&tasks), human))
        }
        Command::Show { id } => {
            let graph = store.read(name)?;
            let task = graph.task(&id)?;
            Ok(Output::new(
                task_json(&graph, task),
                render::task_detail(&graph, task),
            ))
        }
    }
}
