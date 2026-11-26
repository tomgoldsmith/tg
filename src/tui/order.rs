use std::collections::{BTreeMap, BTreeSet};

use crate::model::Graph;

/// Task IDs with every dep before the tasks that wait for it; among the tasks free to come
/// next, the smallest ID goes first. A dep that names no task is ignored, and tasks left on a
/// cycle (only possible in a hand-edited file) follow in ID order.
pub fn topological(graph: &Graph) -> Vec<String> {
    let mut waiting_on: BTreeMap<&str, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for task in &graph.tasks {
        let deps: BTreeSet<&str> = task
            .deps
            .iter()
            .map(String::as_str)
            .filter(|d| graph.find(d).is_some())
            .collect();
        waiting_on.insert(&task.id, deps.len());
        for dep in deps {
            dependents.entry(dep).or_default().push(&task.id);
        }
    }
    let mut free: BTreeSet<&str> = waiting_on
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut out = Vec::with_capacity(graph.tasks.len());
    while let Some(id) = free.pop_first() {
        out.push(id.to_owned());
        for dependent in dependents.get(id).into_iter().flatten() {
            let n = waiting_on
                .get_mut(dependent)
                .expect("every task is counted");
            *n -= 1;
            if *n == 0 {
                free.insert(dependent);
            }
        }
    }
    let placed: BTreeSet<String> = out.iter().cloned().collect();
    out.extend(
        waiting_on
            .keys()
            .filter(|id| !placed.contains(**id))
            .map(|id| (*id).to_owned()),
    );
    out
}
