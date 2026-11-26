use std::collections::HashSet;
use std::fmt::Write;

use anyhow::{Result, bail};

use crate::model::{Graph, State, Task};

/// The dependency cycle that adding the edge `id -> dep` would close, as a path that starts
/// and ends at `id` (`A -> B -> C -> A`), or `None` when the edge is safe.
pub fn cycle_path(graph: &Graph, id: &str, dep: &str) -> Option<Vec<String>> {
    let mut path = vec![id.to_owned()];
    let mut visited = HashSet::new();
    walk_to(graph, dep, id, &mut visited, &mut path).then_some(path)
}

fn walk_to<'g>(
    graph: &'g Graph,
    at: &'g str,
    target: &str,
    visited: &mut HashSet<&'g str>,
    path: &mut Vec<String>,
) -> bool {
    path.push(at.to_owned());
    if at == target {
        return true;
    }
    if visited.insert(at)
        && let Some(task) = graph.find(at)
    {
        for dep in &task.deps {
            if walk_to(graph, dep, target, visited, path) {
                return true;
            }
        }
    }
    path.pop();
    false
}

fn dep_is_finished(graph: &Graph, dep: &str) -> bool {
    graph.find(dep).is_some_and(|t| t.state.is_finished())
}

/// Tasks in `todo` whose deps are all done or dropped.
pub fn ready(graph: &Graph) -> Vec<&Task> {
    graph
        .tasks
        .iter()
        .filter(|t| t.state == State::Todo)
        .filter(|t| t.deps.iter().all(|d| dep_is_finished(graph, d)))
        .collect()
}

/// A dep that holds up the task depending on it.
pub enum Hold<'g> {
    Unfinished(&'g Task),
    /// Named in `deps` but not a task in the graph.
    Missing(&'g str),
}

impl Hold<'_> {
    pub fn id(&self) -> &str {
        match self {
            Hold::Unfinished(task) => &task.id,
            Hold::Missing(id) => id,
        }
    }
}

/// Unfinished tasks that are in `blocked` or have a dep holding them up, each with those deps.
pub fn blocked(graph: &Graph) -> Vec<(&Task, Vec<Hold<'_>>)> {
    graph
        .tasks
        .iter()
        .filter(|t| !t.state.is_finished())
        .filter_map(|t| {
            let holds: Vec<Hold> = t
                .deps
                .iter()
                .filter_map(|d| match graph.find(d) {
                    Some(dep) if dep.state.is_finished() => None,
                    Some(dep) => Some(Hold::Unfinished(dep)),
                    None => Some(Hold::Missing(d)),
                })
                .collect();
            (t.state == State::Blocked || !holds.is_empty()).then_some((t, holds))
        })
        .collect()
}

/// Removes a task. With dependents, refuses unless `force`, which also drops their edges to it.
/// Returns the removed task and the IDs of the tasks that lost an edge.
pub fn remove(graph: &mut Graph, id: &str, force: bool) -> Result<(Task, Vec<String>)> {
    graph.task(id)?;
    let dependents = graph.dependents(id);
    if !dependents.is_empty() && !force {
        bail!(
            "cannot remove {id}: {} depend{} on it; pass --force to remove it and those edges",
            dependents.join(", "),
            if dependents.len() == 1 { "s" } else { "" }
        );
    }
    for task in graph
        .tasks
        .iter_mut()
        .filter(|t| dependents.contains(&t.id))
    {
        task.deps.retain(|d| d != id);
        task.touch();
    }
    let index = graph
        .tasks
        .iter()
        .position(|t| t.id == id)
        .expect("checked above");
    Ok((graph.tasks.remove(index), dependents))
}

fn label(task: &Task) -> String {
    format!("{}: {} [{}]", task.id, task.title, task.state)
}

/// A Mermaid flowchart; an edge points from a dep to the task that waits for it.
pub fn mermaid(graph: &Graph) -> String {
    let node = |id: &str| graph.tasks.iter().position(|t| t.id == id);
    let mut out = String::from("flowchart TD\n");
    for (i, task) in graph.tasks.iter().enumerate() {
        let text = label(task)
            .replace('"', "#quot;")
            .replace("\r\n", "<br>")
            .replace(['\r', '\n'], "<br>");
        let _ = writeln!(out, "  n{i}[\"{text}\"]");
    }
    for (i, task) in graph.tasks.iter().enumerate() {
        for dep in task.deps.iter().filter_map(|d| node(d)) {
            let _ = writeln!(out, "  n{dep} --> n{i}");
        }
    }
    out.pop();
    out
}

fn dot_string(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("\r\n", "\\n")
        .replace(['\r', '\n'], "\\n");
    format!("\"{escaped}\"")
}

/// A Graphviz digraph; an edge points from a dep to the task that waits for it.
pub fn dot(graph: &Graph) -> String {
    let mut out = format!("digraph {} {{\n", dot_string(&graph.name));
    for task in &graph.tasks {
        let _ = writeln!(
            out,
            "  {} [label={}];",
            dot_string(&task.id),
            dot_string(&label(task))
        );
    }
    for task in &graph.tasks {
        for dep in &task.deps {
            let _ = writeln!(out, "  {} -> {};", dot_string(dep), dot_string(&task.id));
        }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(edges: &[(&str, &[&str])]) -> Graph {
        let mut graph = Graph::new("g");
        for (id, deps) in edges {
            let mut task = Task::new(id, id);
            task.deps = deps.iter().map(|d| (*d).to_owned()).collect();
            graph.tasks.push(task);
        }
        graph
    }

    #[test]
    fn closing_a_loop_reports_the_whole_path() {
        let g = graph(&[("A", &["B"]), ("B", &["C"]), ("C", &[])]);
        assert_eq!(
            cycle_path(&g, "C", "A").unwrap().join(" -> "),
            "C -> A -> B -> C"
        );
    }

    #[test]
    fn a_dead_end_explored_first_is_left_out_of_the_path() {
        let g = graph(&[("A", &["B", "C"]), ("B", &[]), ("C", &["D"]), ("D", &[])]);
        assert_eq!(
            cycle_path(&g, "D", "A").unwrap().join(" -> "),
            "D -> A -> C -> D"
        );
    }

    #[test]
    fn a_self_dep_is_a_cycle() {
        let g = graph(&[("A", &[])]);
        assert_eq!(cycle_path(&g, "A", "A").unwrap().join(" -> "), "A -> A");
    }

    #[test]
    fn a_diamond_is_not_a_cycle() {
        let g = graph(&[("A", &[]), ("B", &["A"]), ("C", &["A"]), ("D", &["B"])]);
        assert_eq!(cycle_path(&g, "D", "C"), None);
    }

    #[test]
    fn line_breaks_in_titles_are_escaped_in_mermaid_and_dot() {
        let mut g = graph(&[("A", &[])]);
        g.tasks[0].title = "one\ntwo\r\nthree".into();
        assert!(mermaid(&g).contains("n0[\"A: one<br>two<br>three [todo]\"]"));
        assert!(dot(&g).contains("[label=\"A: one\\ntwo\\nthree [todo]\"];"));
        assert_eq!(dot(&g).lines().count(), 3);
    }

    #[test]
    fn mermaid_escapes_quotes_in_titles() {
        let mut g = graph(&[("A", &[])]);
        g.tasks[0].title = "say \"hi\"".into();
        assert!(mermaid(&g).contains("n0[\"A: say #quot;hi#quot; [todo]\"]"));
    }
}
