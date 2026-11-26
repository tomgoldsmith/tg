use std::collections::BTreeSet;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::{Graph, Task};
use crate::ops;
use crate::tui::order;

/// Everything the viewer shows, apart from the terminal itself.
pub struct App {
    graph: Graph,
    order: Vec<String>,
    ready: BTreeSet<String>,
    selected: Option<String>,
    selected_row: usize,
    pub loaded: String,
    pub error: Option<String>,
}

impl App {
    pub fn new(graph: Graph, clock: String) -> Self {
        let mut app = App {
            graph: Graph::new("-"),
            order: Vec::new(),
            ready: BTreeSet::new(),
            selected: None,
            selected_row: 0,
            loaded: format!("loaded {clock}"),
            error: None,
        };
        app.set_graph(graph);
        app
    }

    fn set_graph(&mut self, graph: Graph) {
        self.order = order::topological(&graph);
        self.ready = ops::ready(&graph).iter().map(|t| t.id.clone()).collect();
        self.graph = graph;
    }

    /// Swaps in a re-read graph. The selection stays on the same task ID; when that task is
    /// gone, it stays on the same row.
    pub fn reloaded(&mut self, graph: Graph, clock: String) {
        self.set_graph(graph);
        self.loaded = format!("reloaded {clock}");
        self.error = None;
    }

    pub fn reload_failed(&mut self, error: &anyhow::Error) {
        self.error = Some(format!(
            "reload failed, showing the last good read: {error:#}"
        ));
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn is_ready(&self, id: &str) -> bool {
        self.ready.contains(id)
    }

    pub fn ready_count(&self) -> usize {
        self.ready.len()
    }

    /// The tasks the list shows, in the order it shows them.
    pub fn visible(&self) -> Vec<&Task> {
        self.order
            .iter()
            .filter_map(|id| self.graph.find(id))
            .collect()
    }

    pub fn selected_index(&self) -> Option<usize> {
        let visible = self.visible();
        if visible.is_empty() {
            return None;
        }
        let by_id = self
            .selected
            .as_deref()
            .and_then(|id| visible.iter().position(|t| t.id == id));
        Some(by_id.unwrap_or(self.selected_row.min(visible.len() - 1)))
    }

    pub fn selected_task(&self) -> Option<&Task> {
        let index = self.selected_index()?;
        self.visible().get(index).copied()
    }

    fn select_row(&mut self, row: usize) {
        let ids: Vec<String> = self.visible().iter().map(|t| t.id.clone()).collect();
        if let Some(id) = ids.get(row) {
            self.selected = Some(id.clone());
            self.selected_row = row;
        }
    }

    fn move_by(&mut self, delta: isize) {
        let Some(current) = self.selected_index() else {
            return;
        };
        let last = self.visible().len() - 1;
        self.select_row(current.saturating_add_signed(delta).min(last));
    }

    #[cfg(test)]
    pub fn select(&mut self, id: &str) {
        if let Some(row) = self.visible().iter().position(|t| t.id == id) {
            self.select_row(row);
        }
    }

    /// Handles one key press; returns true when the viewer should quit.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return true;
        }
        match key.code {
            KeyCode::Char('q') => return true,
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Home => self.select_row(0),
            KeyCode::End => self.move_by(isize::MAX),
            _ => {}
        }
        false
    }
}
