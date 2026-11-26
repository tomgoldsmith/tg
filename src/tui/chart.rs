use std::collections::{BTreeMap, BTreeSet};

use crate::model::Graph;
use crate::tui::order;

pub const BOX_WIDTH: u16 = 28;
pub const BOX_HEIGHT: u16 = 5;
const COLUMN_GAP: u16 = 2;
const WRAP_GAP: u16 = 1;
/// Where edges enter a box's top and leave its bottom. Different offsets keep an edge
/// entering one box from running into an edge leaving the box stacked above it.
const IN_OFFSET: u16 = 12;
const OUT_OFFSET: u16 = 15;

fn shown(graph: &Graph, hide_finished: bool) -> BTreeSet<&str> {
    graph
        .tasks
        .iter()
        .filter(|t| !(hide_finished && t.state.is_finished()))
        .map(|t| t.id.as_str())
        .collect()
}

/// Each shown task's layer: the length of the longest path of shown deps above it, so a task
/// sits below everything it depends on. Hidden deps do not count. With a cycle in a
/// hand-edited file, a task on or below the cycle may not sit below every dep.
pub fn layers(graph: &Graph, hide_finished: bool) -> BTreeMap<String, usize> {
    let shown = shown(graph, hide_finished);
    let mut layers: BTreeMap<String, usize> = BTreeMap::new();
    for id in order::topological(graph) {
        if !shown.contains(id.as_str()) {
            continue;
        }
        let task = graph.find(&id).expect("ordered IDs are tasks");
        let layer = task
            .deps
            .iter()
            .filter(|d| shown.contains(d.as_str()))
            .filter_map(|d| layers.get(d))
            .map(|l| l + 1)
            .max()
            .unwrap_or(0);
        layers.insert(id, layer);
    }
    layers
}

/// The shown tasks row by row. The top row is in ID order; each row below is ordered by the
/// mean position of its deps in the row above, ties by ID.
pub fn rows(graph: &Graph, hide_finished: bool) -> Vec<Vec<String>> {
    let layers = layers(graph, hide_finished);
    let depth = layers.values().max().map_or(0, |l| l + 1);
    let mut rows: Vec<Vec<String>> = vec![Vec::new(); depth];
    for (id, layer) in &layers {
        rows[*layer].push(id.clone());
    }
    for k in 1..rows.len() {
        let above: BTreeMap<&str, usize> = rows[k - 1]
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        let barycentre = |id: &str| {
            let positions: Vec<usize> = graph
                .find(id)
                .map(|t| {
                    t.deps
                        .iter()
                        .filter_map(|d| above.get(d.as_str()))
                        .copied()
                        .collect()
                })
                .unwrap_or_default();
            if positions.is_empty() {
                return f64::INFINITY;
            }
            positions.iter().sum::<usize>() as f64 / positions.len() as f64
        };
        let mut keyed: Vec<(f64, String)> = rows[k]
            .iter()
            .map(|id| (barycentre(id), id.clone()))
            .collect();
        // Rows start in ID order, and the stable sort keeps ties that way.
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows[k] = keyed.into_iter().map(|(_, id)| id).collect();
    }
    rows
}

/// The task, everything it depends on, directly or not, and everything that depends on it.
pub fn chain(graph: &Graph, id: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([id.to_owned()]);
    let mut stack = vec![id.to_owned()];
    while let Some(at) = stack.pop() {
        for dep in graph.find(&at).map(|t| t.deps.clone()).unwrap_or_default() {
            if out.insert(dep.clone()) {
                stack.push(dep);
            }
        }
    }
    let mut stack = vec![id.to_owned()];
    let mut down = BTreeSet::new();
    while let Some(at) = stack.pop() {
        for dependent in graph.dependents(&at) {
            if down.insert(dependent.clone()) {
                stack.push(dependent);
            }
        }
    }
    out.extend(down);
    out
}

pub struct Slot {
    pub id: String,
    pub x: u16,
    pub y: u16,
    pub layer: usize,
    pub line: usize,
}

impl Slot {
    pub fn centre(&self) -> u16 {
        self.x + BOX_WIDTH / 2
    }
}

/// An edge drawn in the gap between a row of boxes and the row below it.
pub struct Edge {
    pub from: String,
    pub to: String,
    pub out_x: u16,
    pub in_x: u16,
    /// First row of the gap, directly under the dep's box.
    pub top: u16,
    /// Gap row the edge runs across on.
    pub track: u16,
    /// Last row of the gap, directly over the dependent's box.
    pub arrow: u16,
}

/// Where every box and edge goes on a canvas of the given width.
pub struct Chart {
    pub slots: Vec<Slot>,
    /// Slot indices per screen line of boxes, top to bottom.
    pub lines: Vec<Vec<usize>>,
    /// Slot indices per layer, in row order.
    pub layers: Vec<Vec<usize>>,
    pub edges: Vec<Edge>,
    /// Shown deps of each task that no edge draws, because they are not in the line of boxes
    /// directly above.
    pub undrawn: BTreeMap<String, Vec<String>>,
    pub height: u16,
}

impl Chart {
    pub fn slot(&self, id: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.id == id)
    }
}

pub fn lay_out(graph: &Graph, hide_finished: bool, width: u16) -> Chart {
    let rows = rows(graph, hide_finished);
    let per_line = usize::from(((width + COLUMN_GAP) / (BOX_WIDTH + COLUMN_GAP)).max(1));
    let mut chart = Chart {
        slots: Vec::new(),
        lines: Vec::new(),
        layers: Vec::new(),
        edges: Vec::new(),
        undrawn: BTreeMap::new(),
        height: 0,
    };
    let mut y = 0u16;
    for (layer, row) in rows.iter().enumerate() {
        let mut layer_slots = Vec::new();
        for (i, chunk) in row.chunks(per_line).enumerate() {
            if i > 0 {
                y += WRAP_GAP;
            } else if layer > 0 {
                y += route_gap(graph, &mut chart, chunk, y);
            }
            let line = chart.lines.len();
            let mut line_slots = Vec::new();
            for (j, id) in chunk.iter().enumerate() {
                line_slots.push(chart.slots.len());
                chart.slots.push(Slot {
                    id: id.clone(),
                    x: j as u16 * (BOX_WIDTH + COLUMN_GAP),
                    y,
                    layer,
                    line,
                });
            }
            layer_slots.extend(line_slots.iter().copied());
            chart.lines.push(line_slots);
            y += BOX_HEIGHT;
        }
        chart.layers.push(layer_slots);
    }
    chart.height = y;
    let shown = shown(graph, hide_finished);
    let drawn: BTreeSet<(&str, &str)> = chart
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    for slot in &chart.slots {
        let task = graph.find(&slot.id).expect("slots are tasks");
        let undrawn: Vec<String> = task
            .deps
            .iter()
            .filter(|d| {
                shown.contains(d.as_str()) && !drawn.contains(&(d.as_str(), slot.id.as_str()))
            })
            .cloned()
            .collect();
        if !undrawn.is_empty() {
            chart.undrawn.insert(slot.id.clone(), undrawn);
        }
    }
    chart
}

/// Routes edges from the last line of boxes placed so far to the boxes in `targets`, which
/// start below a gap at `top`, and returns the gap's height. Each dep gets its own track, so
/// two deps' lines never run along the same row; they cross, or join at a box.
fn route_gap(graph: &Graph, chart: &mut Chart, targets: &[String], top: u16) -> u16 {
    let Some(above) = chart.lines.last() else {
        return 1;
    };
    let sources: Vec<(String, u16)> = above
        .iter()
        .map(|i| (chart.slots[*i].id.clone(), chart.slots[*i].x))
        .collect();
    let mut pairs: Vec<(usize, String, u16, u16)> = Vec::new();
    for (t, target) in targets.iter().enumerate() {
        let deps = &graph.find(target).expect("targets are tasks").deps;
        let target_x = t as u16 * (BOX_WIDTH + COLUMN_GAP);
        for (s, (source, source_x)) in sources.iter().enumerate() {
            if deps.contains(source) {
                pairs.push((s, target.clone(), *source_x, target_x));
            }
        }
    }
    let used: BTreeSet<usize> = pairs.iter().map(|p| p.0).collect();
    if used.is_empty() {
        return 1;
    }
    let track_of: BTreeMap<usize, u16> = used
        .iter()
        .enumerate()
        .map(|(i, s)| (*s, i as u16))
        .collect();
    let tracks = used.len() as u16;
    for (s, target, source_x, target_x) in pairs {
        chart.edges.push(Edge {
            from: sources[s].0.clone(),
            to: target,
            out_x: source_x + OUT_OFFSET,
            in_x: target_x + IN_OFFSET,
            top,
            track: top + track_of[&s],
            arrow: top + tracks,
        });
    }
    tracks + 1
}
