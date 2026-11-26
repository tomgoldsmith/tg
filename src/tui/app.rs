use std::collections::BTreeSet;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::{Decision, Graph, State, Task};
use crate::ops;
use crate::tui::order;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Tasks,
    Decisions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Dependencies,
    State,
}

/// Where `s` puts each state, active work first.
fn state_rank(state: State) -> u8 {
    match state {
        State::InProgress => 0,
        State::Review => 1,
        State::Blocked => 2,
        State::Todo => 3,
        State::Done => 4,
        State::Dropped => 5,
    }
}

/// The states `f` steps through, after "all".
const FILTER_CYCLE: [State; 6] = [
    State::Todo,
    State::InProgress,
    State::Review,
    State::Blocked,
    State::Done,
    State::Dropped,
];

/// Everything the viewer shows, apart from the terminal itself.
pub struct App {
    graph: Graph,
    order: Vec<String>,
    ready: BTreeSet<String>,
    selected: Option<String>,
    selected_row: usize,
    decision_row: usize,
    pub tab: Tab,
    pub sort: Sort,
    pub state_filter: Option<State>,
    pub ready_only: bool,
    pub text_filter: String,
    pub typing_filter: bool,
    pub show_help: bool,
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
            decision_row: 0,
            tab: Tab::Tasks,
            sort: Sort::Dependencies,
            state_filter: None,
            ready_only: false,
            text_filter: String::new(),
            typing_filter: false,
            show_help: false,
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
        let needle = self.text_filter.to_lowercase();
        let mut tasks: Vec<&Task> = self
            .order
            .iter()
            .filter_map(|id| self.graph.find(id))
            .filter(|t| self.state_filter.is_none_or(|s| t.state == s))
            .filter(|t| !self.ready_only || self.is_ready(&t.id))
            .filter(|t| {
                needle.is_empty()
                    || t.id.to_lowercase().contains(&needle)
                    || t.title.to_lowercase().contains(&needle)
            })
            .collect();
        if self.sort == Sort::State {
            tasks.sort_by_key(|t| state_rank(t.state));
        }
        tasks
    }

    pub fn decisions(&self) -> &[Decision] {
        &self.graph.decisions
    }

    pub fn selected_decision_index(&self) -> Option<usize> {
        let count = self.decisions().len();
        (count > 0).then(|| self.decision_row.min(count - 1))
    }

    pub fn selected_decision(&self) -> Option<&Decision> {
        self.decisions().get(self.selected_decision_index()?)
    }

    fn move_decision_by(&mut self, delta: isize) {
        if let Some(current) = self.selected_decision_index() {
            let last = self.decisions().len() - 1;
            self.decision_row = current.saturating_add_signed(delta).min(last);
        }
    }

    fn cycle_state_filter(&mut self) {
        self.state_filter = match self.state_filter {
            None => Some(FILTER_CYCLE[0]),
            Some(state) => {
                let at = FILTER_CYCLE.iter().position(|s| *s == state).unwrap_or(0);
                FILTER_CYCLE.get(at + 1).copied()
            }
        };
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
        if self.typing_filter {
            self.on_filter_key(key.code);
            return false;
        }
        if self.show_help {
            self.show_help = false;
            return key.code == KeyCode::Char('q');
        }
        let tasks = self.tab == Tab::Tasks;
        match key.code {
            KeyCode::Char('q') => return true,
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Tab | KeyCode::BackTab => {
                self.tab = if tasks { Tab::Decisions } else { Tab::Tasks };
            }
            KeyCode::Char('j') | KeyCode::Down if tasks => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up if tasks => self.move_by(-1),
            KeyCode::Home if tasks => self.select_row(0),
            KeyCode::End if tasks => self.move_by(isize::MAX),
            KeyCode::Char('j') | KeyCode::Down => self.move_decision_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_decision_by(-1),
            KeyCode::Home => self.decision_row = 0,
            KeyCode::End => self.move_decision_by(isize::MAX),
            KeyCode::Char('f') if tasks => self.cycle_state_filter(),
            KeyCode::Char('r') if tasks => self.ready_only = !self.ready_only,
            KeyCode::Char('s') if tasks => {
                self.sort = match self.sort {
                    Sort::Dependencies => Sort::State,
                    Sort::State => Sort::Dependencies,
                };
            }
            KeyCode::Char('/') if tasks => self.typing_filter = true,
            KeyCode::Esc if tasks => self.text_filter.clear(),
            _ => {}
        }
        false
    }

    fn on_filter_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.text_filter.clear();
                self.typing_filter = false;
            }
            KeyCode::Enter => self.typing_filter = false,
            KeyCode::Backspace => {
                self.text_filter.pop();
            }
            KeyCode::Char(c) => self.text_filter.push(c),
            _ => {}
        }
    }
}
