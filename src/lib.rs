pub mod cli;
pub mod copy;
pub mod model;
pub mod ops;
mod render;
mod skill;
pub mod store;
mod tui;

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use serde_json::{Value, json};

use cli::{Changes, Cli, Command, CriterionAction, DepAction, Field, GraphFormat, SkillAction};
use model::{
    Criterion, CriterionStatus, Decision, DecisionStatus, Graph, Note, State, Task, validate_name,
    validate_prefix,
};
use store::Store;

/// What a command prints: `json` under `--json`, `human` otherwise.
pub struct Output {
    pub json: Value,
    pub human: String,
}

impl Output {
    pub(crate) fn new(json: Value, human: impl Into<String>) -> Self {
        Output {
            json,
            human: human.into(),
        }
    }
}

pub(crate) fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("model types always serialize")
}

/// A graph as `init` prints it: as stored, with `prefix`, `last_number`, `objective` and
/// `criteria` present when unset, since the file leaves them out.
fn graph_json(graph: &Graph) -> Value {
    let mut value = to_json(graph);
    value["prefix"] = json!(graph.prefix);
    value["last_number"] = json!(graph.last_number);
    value["objective"] = json!(graph.objective);
    value["criteria"] = to_json(&graph.criteria);
    value
}

/// What `tg status` prints under `--json`.
fn status_json(graph: &Graph) -> Value {
    let open: Vec<&str> = graph
        .criteria
        .iter()
        .filter(|c| c.status == CriterionStatus::Open)
        .map(|c| c.id.as_str())
        .collect();
    let mut tasks: serde_json::Map<String, Value> = State::value_variants()
        .iter()
        .map(|state| {
            let count = graph.tasks.iter().filter(|t| t.state == *state).count();
            (state.as_str().to_owned(), json!(count))
        })
        .collect();
    tasks.insert("unfinished".to_owned(), json!(graph.unfinished_count()));
    json!({
        "criteria": to_json(&graph.criteria),
        "done": graph.is_done(),
        "name": graph.name,
        "objective": graph.objective,
        "open": open,
        "tasks": tasks,
    })
}

fn criterion_action(graph: &mut Graph, action: CriterionAction) -> Result<(Criterion, String)> {
    let (criterion, human) = match action {
        CriterionAction::Add { text, by } => {
            let criterion = Criterion::new(graph.next_criterion_id(), text, by);
            graph.criteria.push(criterion.clone());
            let human = format!("added {}", criterion.id);
            (criterion, human)
        }
        CriterionAction::Met { id, by, evidence } => {
            let criterion = graph.criterion_mut(&id)?;
            match criterion.status {
                CriterionStatus::Open => {}
                CriterionStatus::Met => bail!("{id} is already met"),
                CriterionStatus::Dropped => {
                    bail!("{id} is dropped: run `tg criterion reopen {id}` first")
                }
            }
            criterion.close(CriterionStatus::Met, by, evidence);
            let criterion = criterion.clone();
            let human = if graph.is_done() {
                format!(
                    "{id} is met; every criterion is met, so graph {} is done",
                    graph.name
                )
            } else {
                format!("{id} is met")
            };
            (criterion, human)
        }
        CriterionAction::Drop { id, by, reason } => {
            let criterion = graph.criterion_mut(&id)?;
            if criterion.status == CriterionStatus::Dropped {
                bail!("{id} is already dropped");
            }
            criterion.close(CriterionStatus::Dropped, by, Some(reason));
            (criterion.clone(), format!("dropped {id}"))
        }
        CriterionAction::Reopen { id } => {
            let criterion = graph.criterion_mut(&id)?;
            if criterion.status == CriterionStatus::Open {
                bail!("{id} is already open");
            }
            criterion.reopen();
            (criterion.clone(), format!("{id} is open again"))
        }
    };
    Ok((criterion, human))
}

/// A task as printed: as stored, with `brief` present as `null` when unset, since the file
/// leaves it out.
fn task_value(task: &Task) -> Value {
    let mut value = to_json(task);
    value["brief"] = json!(task.brief);
    value
}

fn tasks_value(tasks: &[&Task]) -> Value {
    Value::Array(tasks.iter().map(|t| task_value(t)).collect())
}

/// The brief from `--brief` or `--brief-file`, which reads stdin for `-`.
fn read_brief(brief: Option<String>, file: Option<String>) -> Result<Option<String>> {
    let Some(path) = file else {
        return Ok(brief);
    };
    let text = if path == "-" {
        std::io::read_to_string(std::io::stdin()).context("cannot read the brief from stdin")?
    } else {
        std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read the brief from {path}"))?
    };
    let text = text.trim_end();
    if text.is_empty() {
        bail!("the brief in {path} is empty; to remove a brief, use `tg set <ID> --clear brief`");
    }
    Ok(Some(text.to_owned()))
}

fn task_json(graph: &Graph, task: &Task) -> Value {
    let mut value = task_value(task);
    value["dependents"] = json!(graph.dependents(&task.id));
    value
}

fn apply_changes(task: &mut Task, changes: Changes) -> Result<()> {
    let Changes {
        state,
        title,
        brief,
        brief_file: _,
        repo,
        branch,
        worktree,
        head,
        pr,
        owner,
        clear,
    } = changes;
    let sets = |field: Field| match field {
        Field::Brief => brief.is_some(),
        Field::Repo => repo.is_some(),
        Field::Branch => branch.is_some(),
        Field::Worktree => worktree.is_some(),
        Field::Head => head.is_some(),
        Field::Pr => pr.is_some(),
        Field::Owner => owner.is_some(),
    };
    if let Some(field) = clear.iter().find(|f| sets(**f)) {
        bail!("--{0} and --clear {0} both given: pick one", field.as_str());
    }
    let optional_fields = [
        Field::Brief,
        Field::Repo,
        Field::Branch,
        Field::Worktree,
        Field::Head,
        Field::Pr,
        Field::Owner,
    ];
    let sets_nothing = state.is_none()
        && title.is_none()
        && clear.is_empty()
        && !optional_fields.into_iter().any(sets);
    if sets_nothing {
        bail!("nothing to change: pass a field such as --state, or --clear <field>");
    }
    if let Some(state) = state {
        task.state = state;
    }
    if let Some(title) = title {
        task.title = title;
    }
    task.brief = brief.or(task.brief.take());
    task.repo = repo.or(task.repo.take());
    task.branch = branch.or(task.branch.take());
    task.worktree = worktree.or(task.worktree.take());
    task.head = head.or(task.head.take());
    task.pr = pr.or(task.pr.take());
    task.owner = owner.or(task.owner.take());
    for field in clear {
        match field {
            Field::Brief => task.brief = None,
            Field::Repo => task.repo = None,
            Field::Branch => task.branch = None,
            Field::Worktree => task.worktree = None,
            Field::Head => task.head = None,
            Field::Pr => task.pr = None,
            Field::Owner => task.owner = None,
        }
    }
    task.touch();
    Ok(())
}

/// A worktree path as stored: joined to the current directory, so it still points at the same
/// place when read from another directory. Symlinks are left as given, so a path is stored the
/// same way before and after the worktree exists.
fn absolute_worktree(path: String) -> Result<String> {
    let absolute = std::path::absolute(&path)
        .with_context(|| format!("cannot make the worktree path {path} absolute"))?;
    match absolute.into_os_string().into_string() {
        Ok(absolute) => Ok(absolute),
        Err(absolute) => bail!("the worktree path {} is not UTF-8", absolute.display()),
    }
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
        Command::Init { name, prefix } => {
            let graph = store.create_with_prefix(&name, prefix.as_deref())?;
            let path = store.graph_path(&name);
            let numbering = match &graph.prefix {
                Some(prefix) => {
                    format!("; tasks are numbered {}, …", model::numbered_id(prefix, 1))
                }
                None => String::new(),
            };
            Ok(Output::new(
                graph_json(&graph),
                format!("created graph {name} at {}{numbering}", path.display()),
            ))
        }
        Command::Graphs => {
            let names = store.list()?;
            let human = if names.is_empty() {
                format!("no graphs in {}", store.dir().display())
            } else {
                graphs_table(&store, &names)
            };
            Ok(Output::new(json!(names), human))
        }
        Command::View { .. } if cli.json => {
            bail!("the argument '--json' cannot be used with 'tg view': the viewer is interactive")
        }
        Command::View { book } => {
            let book = match book {
                Some(name) => tui::BookChoice::Flag(name),
                None => std::env::var("TG_BOOK")
                    .ok()
                    .filter(|name| !name.is_empty())
                    .map_or(tui::BookChoice::None, tui::BookChoice::Env),
            };
            tui::run(&store, cli.graph, book).map(|()| Output::new(Value::Null, ""))
        }
        Command::Copy { book, action } => copy::run(book, action),
        Command::Skill {
            action: SkillAction::Install { dir, force },
        } => {
            let dir = match dir {
                Some(dir) => std::path::PathBuf::from(dir),
                None => skill::default_dir()?,
            };
            let target = skill::install(&dir, force)?;
            let files: Vec<&str> = skill::FILES.iter().map(|(name, _)| *name).collect();
            Ok(Output::new(
                json!({ "dir": target, "files": files, "name": skill::NAME }),
                format!(
                    "installed the {} skill in {}; start it in Claude Code with /{}",
                    skill::NAME,
                    target.display(),
                    skill::NAME
                ),
            ))
        }
        command => {
            let name = selected_graph(cli.graph)?;
            run_on_graph(&store, &name, command)
        }
    }
}

/// One graph per line, followed by its numbering for those with a prefix. A graph that cannot
/// be read is still listed, without one.
fn graphs_table(store: &Store, names: &[String]) -> String {
    let numberings: Vec<Option<String>> = names
        .iter()
        .map(|name| {
            let prefix = store.read(name).ok()?.prefix?;
            Some(format!("{prefix}-NN"))
        })
        .collect();
    let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    let lines: Vec<String> = names
        .iter()
        .zip(&numberings)
        .map(|(name, numbering)| match numbering {
            Some(numbering) => format!("{name:<width$}  {numbering}"),
            None => name.clone(),
        })
        .collect();
    lines.join("\n")
}

fn run_on_graph(store: &Store, name: &str, command: Command) -> Result<Output> {
    match command {
        Command::Init { .. }
        | Command::Graphs
        | Command::View { .. }
        | Command::Copy { .. }
        | Command::Skill { .. } => {
            unreachable!("handled without a graph")
        }
        Command::Prefix { prefix } => {
            validate_prefix(&prefix)?;
            let (changed, next) = store.update(name, |graph| {
                let changed = graph.set_prefix(&prefix)?;
                Ok((changed, graph.next_id()?.expect("the prefix is set")))
            })?;
            let human = if changed {
                format!("graph {name} now numbers its tasks {prefix}-NN; the next is {next}")
            } else {
                format!("graph {name} already numbers its tasks {prefix}-NN; the next is {next}")
            };
            Ok(Output::new(
                json!({ "name": name, "next_id": next, "prefix": prefix }),
                human,
            ))
        }
        Command::Add {
            first,
            second,
            brief,
            brief_file,
            repo,
            branch,
            worktree,
            owner,
            deps,
        } => {
            let (id, title) = match second {
                Some(title) => (Some(first), title),
                None => (None, first),
            };
            if let Some(id) = &id {
                validate_name("task ID", id)?;
            }
            let worktree = worktree.map(absolute_worktree).transpose()?;
            let brief = read_brief(brief, brief_file)?;
            let (task, title_looks_like_an_id) = store.update(name, |graph| {
                if let Some(id) = id.as_deref()
                    && graph.find(id).is_some()
                {
                    bail!("task {id} already exists in graph {name}");
                }
                let title_looks_like_an_id = id.is_none() && graph.is_numbered_id(&title);
                let id = graph.claim_id(id.as_deref())?;
                if deps.contains(&id) {
                    bail!(
                        "cannot add {id}: depending on itself would create the cycle {id} -> {id}"
                    );
                }
                if let Some(dep) = deps.iter().find(|d| graph.find(d).is_none()) {
                    bail!("cannot add {id}: dependency {dep} is not a task in graph {name}");
                }
                let mut task = Task::new(&id, &title);
                task.brief = brief;
                task.repo = repo;
                task.branch = branch;
                task.worktree = worktree;
                task.owner = owner;
                task.deps = deps;
                task.deps.sort();
                task.deps.dedup();
                graph.tasks.push(task.clone());
                Ok((task, title_looks_like_an_id))
            })?;
            if title_looks_like_an_id {
                eprintln!(
                    "tg: took {} as the title; to give the ID, pass a title too",
                    task.title
                );
            }
            Ok(Output::new(task_value(&task), format!("added {}", task.id)))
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
            Ok(Output::new(tasks_value(&tasks), human))
        }
        Command::Show { id } => {
            let graph = store.read(name)?;
            let task = graph.task(&id)?;
            Ok(Output::new(
                task_json(&graph, task),
                render::task_detail(&graph, task),
            ))
        }
        Command::Set { id, mut changes } => {
            changes.worktree = changes.worktree.map(absolute_worktree).transpose()?;
            if changes.brief_file.is_some() && changes.clear.contains(&Field::Brief) {
                bail!("--brief-file and --clear brief both given: pick one");
            }
            changes.brief = read_brief(changes.brief.take(), changes.brief_file.take())?;
            let task = store.update(name, |graph| {
                let task = graph.task_mut(&id)?;
                apply_changes(task, changes)?;
                Ok(task.clone())
            })?;
            Ok(Output::new(task_value(&task), format!("updated {id}")))
        }
        Command::Dep {
            action: DepAction::Add { id, dep },
        } => {
            let (task, added) = store.update(name, |graph| {
                graph.task(&id)?;
                graph.task(&dep)?;
                if let Some(path) = ops::cycle_path(graph, &id, &dep) {
                    bail!(
                        "cannot make {id} depend on {dep}: it would create the cycle {}",
                        path.join(" -> ")
                    );
                }
                let task = graph.task_mut(&id)?;
                let added = !task.deps.contains(&dep);
                if added {
                    task.deps.push(dep.clone());
                    task.deps.sort();
                    task.touch();
                }
                Ok((task.clone(), added))
            })?;
            let human = if added {
                format!("{id} now depends on {dep}")
            } else {
                format!("{id} already depends on {dep}")
            };
            Ok(Output::new(task_value(&task), human))
        }
        Command::Dep {
            action: DepAction::Rm { id, dep },
        } => {
            let task = store.update(name, |graph| {
                let task = graph.task_mut(&id)?;
                if !task.deps.contains(&dep) {
                    bail!("{id} does not depend on {dep}");
                }
                task.deps.retain(|d| *d != dep);
                task.touch();
                Ok(task.clone())
            })?;
            Ok(Output::new(
                task_value(&task),
                format!("{id} no longer depends on {dep}"),
            ))
        }
        Command::Rm { id, force } => {
            let (task, unlinked) = store.update(name, |graph| ops::remove(graph, &id, force))?;
            let human = if unlinked.is_empty() {
                format!("removed {id}")
            } else {
                format!("removed {id} and its edges from {}", unlinked.join(", "))
            };
            Ok(Output::new(
                json!({ "removed": task_value(&task), "unlinked": unlinked }),
                human,
            ))
        }
        Command::Note { id, text, by } => {
            let task = store.update(name, |graph| {
                let task = graph.task_mut(&id)?;
                task.notes.push(Note {
                    at: model::now(),
                    by,
                    text,
                });
                task.touch();
                Ok(task.clone())
            })?;
            Ok(Output::new(task_value(&task), format!("noted on {id}")))
        }
        Command::Ready => {
            let graph = store.read(name)?;
            let tasks = ops::ready(&graph);
            let human = if tasks.is_empty() {
                "no tasks ready".to_owned()
            } else {
                render::task_table(&tasks)
            };
            Ok(Output::new(tasks_value(&tasks), human))
        }
        Command::Blocked => {
            let graph = store.read(name)?;
            let blocked = ops::blocked(&graph);
            let json: Vec<Value> = blocked
                .iter()
                .map(|(task, holds)| {
                    let missing: Vec<&str> = holds
                        .iter()
                        .filter(|h| matches!(h, ops::Hold::Missing(_)))
                        .map(ops::Hold::id)
                        .collect();
                    let mut value = task_value(task);
                    value["waiting_on"] =
                        json!(holds.iter().map(ops::Hold::id).collect::<Vec<_>>());
                    value["missing"] = json!(missing);
                    value
                })
                .collect();
            let human = if blocked.is_empty() {
                "no tasks blocked".to_owned()
            } else {
                render::blocked_table(&blocked)
            };
            Ok(Output::new(json!(json), human))
        }
        Command::Graph { format } => {
            let graph = store.read(name)?;
            let (label, text) = match format {
                GraphFormat::Mermaid => ("mermaid", ops::mermaid(&graph)),
                GraphFormat::Dot => ("dot", ops::dot(&graph)),
            };
            Ok(Output::new(json!({ "format": label, "text": text }), text))
        }
        Command::Decide {
            text,
            by,
            default,
            tasks,
        } => {
            let decision = store.update(name, |graph| {
                for id in &tasks {
                    graph.task(id)?;
                }
                let mut tasks = tasks;
                tasks.sort();
                tasks.dedup();
                let decision = Decision {
                    id: graph.next_decision_id(),
                    at: model::now(),
                    by,
                    text,
                    status: if default {
                        DecisionStatus::LiveDefault
                    } else {
                        DecisionStatus::Ruled
                    },
                    tasks,
                    ruled_at: None,
                    ruled_by: None,
                };
                graph.decisions.push(decision.clone());
                Ok(decision)
            })?;
            let human = format!("recorded {} ({})", decision.id, decision.status.as_str());
            Ok(Output::new(to_json(&decision), human))
        }
        Command::Decisions => {
            let graph = store.read(name)?;
            let human = if graph.decisions.is_empty() {
                "no decisions".to_owned()
            } else {
                render::decision_table(&graph.decisions)
            };
            Ok(Output::new(to_json(&graph.decisions), human))
        }
        Command::Objective { text } => {
            let status = store.update(name, |graph| {
                graph.objective = Some(text);
                Ok(status_json(graph))
            })?;
            Ok(Output::new(
                status,
                format!("set the objective of graph {name}"),
            ))
        }
        Command::Criterion { action } => {
            let (criterion, human) = store.update(name, |graph| criterion_action(graph, action))?;
            Ok(Output::new(to_json(&criterion), human))
        }
        Command::Status => {
            let graph = store.read(name)?;
            Ok(Output::new(status_json(&graph), render::status(&graph)))
        }
        Command::Rule { id, by } => {
            let decision = store.update(name, |graph| {
                let decision = graph.decision_mut(&id)?;
                if decision.status == DecisionStatus::Ruled {
                    bail!("{id} is already a ruling");
                }
                decision.status = DecisionStatus::Ruled;
                decision.ruled_at = Some(model::now());
                decision.ruled_by = Some(by);
                Ok(decision.clone())
            })?;
            Ok(Output::new(
                to_json(&decision),
                format!("{id} is now ruled"),
            ))
        }
    }
}
