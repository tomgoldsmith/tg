use std::collections::{BTreeMap, BTreeSet};

use crate::model::Graph;

/// Every task ID once, each after the tasks it depends on; among the tasks free to come next,
/// the smallest ID goes first. A dep that names no task is ignored, and a task listed twice
/// (only possible in a hand-edited file) counts once, with the deps of its first entry.
///
/// When only tasks on a cycle are left, the first cycle found from the smallest remaining ID
/// is placed whole, in ID order, and ordering carries on, so tasks below a cycle still come
/// after it.
pub fn topological(graph: &Graph) -> Vec<String> {
    let mut deps_of: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for task in &graph.tasks {
        if deps_of.contains_key(task.id.as_str()) {
            continue;
        }
        let deps = task
            .deps
            .iter()
            .map(String::as_str)
            .filter(|d| graph.find(d).is_some())
            .collect();
        deps_of.insert(&task.id, deps);
    }
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, deps) in &deps_of {
        for dep in deps {
            dependents.entry(dep).or_default().push(id);
        }
    }
    let waiting_on: BTreeMap<&str, usize> =
        deps_of.iter().map(|(id, deps)| (*id, deps.len())).collect();
    let mut walk = Walk {
        free: waiting_on
            .iter()
            .filter(|(_, n)| **n == 0)
            .map(|(id, _)| *id)
            .collect(),
        waiting_on,
        dependents,
        placed: BTreeSet::new(),
        out: Vec::with_capacity(deps_of.len()),
    };
    loop {
        while let Some(id) = walk.free.pop_first() {
            walk.place(id);
        }
        let Some(start) = deps_of.keys().find(|id| !walk.placed.contains(**id)) else {
            break;
        };
        for id in cycle_above(&deps_of, &walk.placed, start) {
            walk.place(id);
        }
    }
    walk.out
}

struct Walk<'g> {
    waiting_on: BTreeMap<&'g str, usize>,
    dependents: BTreeMap<&'g str, Vec<&'g str>>,
    free: BTreeSet<&'g str>,
    placed: BTreeSet<&'g str>,
    out: Vec<String>,
}

impl<'g> Walk<'g> {
    fn place(&mut self, id: &'g str) {
        if !self.placed.insert(id) {
            return;
        }
        self.out.push(id.to_owned());
        for dependent in self.dependents.get(id).into_iter().flatten() {
            let n = self
                .waiting_on
                .get_mut(dependent)
                .expect("every task is counted");
            *n -= 1;
            if *n == 0 && !self.placed.contains(dependent) {
                self.free.insert(dependent);
            }
        }
    }
}

/// Follows unplaced deps up from `start`, smallest ID first, until a task repeats, and
/// returns that cycle sorted by ID. Every unplaced task left when nothing is free has an
/// unplaced dep, so the walk always closes a cycle.
fn cycle_above<'g>(
    deps_of: &BTreeMap<&'g str, BTreeSet<&'g str>>,
    placed: &BTreeSet<&str>,
    start: &'g str,
) -> Vec<&'g str> {
    let mut path: Vec<&str> = Vec::new();
    let mut at = start;
    loop {
        if let Some(i) = path.iter().position(|p| *p == at) {
            let mut cycle = path.split_off(i);
            cycle.sort();
            return cycle;
        }
        path.push(at);
        at = deps_of[at]
            .iter()
            .copied()
            .find(|d| !placed.contains(d))
            .expect("an unplaced task left when nothing is free waits on an unplaced dep");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Task;

    fn graph(tasks: &[(&str, &[&str])]) -> Graph {
        let mut graph = Graph::new("g");
        for (id, deps) in tasks {
            let mut task = Task::new(id, id);
            task.deps = deps.iter().map(|d| (*d).to_owned()).collect();
            graph.tasks.push(task);
        }
        graph
    }

    #[test]
    fn cycles_and_self_deps_still_list_every_id_once() {
        let g = graph(&[("x", &["y"]), ("y", &["x"]), ("z", &["z"]), ("w", &[])]);
        let mut order = topological(&g);
        order.sort();
        assert_eq!(order, ["w", "x", "y", "z"]);
    }

    #[test]
    fn ties_come_out_by_id_whatever_the_file_order() {
        let g = graph(&[("c", &[]), ("a", &[]), ("d", &["c"]), ("b", &[])]);
        assert_eq!(topological(&g), ["a", "b", "c", "d"]);
    }

    #[test]
    fn a_task_listed_twice_counts_once() {
        let g = graph(&[("a", &[]), ("b", &["a"]), ("b", &["a"]), ("c", &["b"])]);
        assert_eq!(topological(&g), ["a", "b", "c"]);
    }

    #[test]
    fn tasks_below_a_cycle_come_after_it() {
        let g = graph(&[("a", &["p"]), ("p", &["q"]), ("q", &["p"])]);
        assert_eq!(topological(&g), ["p", "q", "a"]);
    }
}
