use std::cell::Cell;
use std::collections::BTreeSet;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::copy::model::Book;
use crate::model::{Criterion, Decision, Graph, State, Task};
use crate::ops;
use crate::tui::chart::{self, Chart};
use crate::tui::copybook::Copybook;
use crate::tui::order;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Tasks,
    Chart,
    Decisions,
    Objective,
    Copy,
}

const GRAPH_TABS: [Tab; 4] = [Tab::Tasks, Tab::Chart, Tab::Decisions, Tab::Objective];

/// The chart's width before the first draw tells it the real one.
const DEFAULT_CHART_WIDTH: u16 = 118;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Dependencies,
    State,
}

/// Active work first: the order `s` sorts by and `f` steps through after "all".
pub const STATE_ORDER: [State; 6] = [
    State::InProgress,
    State::Review,
    State::Blocked,
    State::Todo,
    State::Done,
    State::Dropped,
];

fn state_rank(state: State) -> usize {
    STATE_ORDER
        .iter()
        .position(|s| *s == state)
        .expect("every state is in STATE_ORDER")
}

/// Everything the viewer shows, apart from the terminal itself.
pub struct App {
    /// Empty, and on no tab, when the viewer opened on a book alone.
    graph: Graph,
    order: Vec<String>,
    ready: BTreeSet<String>,
    /// The task last chosen in the list, kept while a filter or reload hides it.
    selected: Option<String>,
    /// The row the chosen task was last shown on; the list shows this row while it is hidden.
    selected_row: usize,
    decision_row: usize,
    criterion_row: usize,
    pub tab: Tab,
    /// The tabs shown, in the order Tab steps through them.
    tabs: Vec<Tab>,
    copybook: Option<Copybook>,
    pub sort: Sort,
    pub state_filter: Option<State>,
    pub ready_only: bool,
    pub text_filter: String,
    pub typing_filter: bool,
    pub show_help: bool,
    pub loaded: String,
    pub error: Option<String>,
    /// Shown in the status line while no error is.
    pub note: Option<String>,
    /// The task last chosen in the chart, kept while `d` or a reload hides it.
    chart_selected: Option<String>,
    pub hide_finished: bool,
    /// Set while drawing, so key handling can lay the chart out at the width on screen.
    pub chart_width: Cell<u16>,
    pub chart_scroll: Cell<u16>,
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
            criterion_row: 0,
            tab: Tab::Tasks,
            tabs: GRAPH_TABS.to_vec(),
            copybook: None,
            sort: Sort::Dependencies,
            state_filter: None,
            ready_only: false,
            text_filter: String::new(),
            typing_filter: false,
            show_help: false,
            loaded: format!("loaded {clock}"),
            error: None,
            note: None,
            chart_selected: None,
            hide_finished: false,
            chart_width: Cell::new(DEFAULT_CHART_WIDTH),
            chart_scroll: Cell::new(0),
        };
        app.set_graph(graph);
        app.sync_selections();
        app
    }

    /// Adds a Copy tab on `book` after the graph's tabs.
    pub fn with_book(mut self, book: Book) -> Self {
        self.tabs.push(Tab::Copy);
        self.copybook = Some(Copybook::new(book));
        self
    }

    /// A viewer with only a Copy tab, on `book`.
    pub fn book_only(book: Book, clock: String) -> Self {
        let mut app = App::new(Graph::new("-"), clock).with_book(book);
        app.tabs = vec![Tab::Copy];
        app.tab = Tab::Copy;
        app
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn has_graph(&self) -> bool {
        self.tabs.contains(&Tab::Tasks)
    }

    pub fn copybook(&self) -> Option<&Copybook> {
        self.copybook.as_ref()
    }

    #[cfg(test)]
    pub fn copybook_mut(&mut self) -> Option<&mut Copybook> {
        self.copybook.as_mut()
    }

    pub fn book_reloaded(&mut self, book: Book, clock: String) {
        if let Some(copybook) = &mut self.copybook {
            copybook.reloaded(book);
            self.loaded = format!("reloaded {clock}");
        }
    }

    pub fn book_reload_failed(&mut self, error: &anyhow::Error) {
        if let Some(copybook) = &mut self.copybook {
            copybook.reload_failed(error);
        }
    }

    /// Every reload error to show, the graph's first.
    pub fn errors(&self) -> Vec<&str> {
        let book_error = self.copybook.as_ref().and_then(|c| c.error.as_deref());
        self.error
            .as_deref()
            .into_iter()
            .chain(book_error)
            .collect()
    }

    fn step_tab(&mut self, delta: isize) {
        let count = self.tabs.len() as isize;
        let at = self.tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as isize;
        self.tab = self.tabs[(at + delta).rem_euclid(count) as usize];
    }

    /// The text filter of the tab on screen: the Copy tab has its own.
    pub fn active_text_filter(&self) -> &str {
        match (self.tab, &self.copybook) {
            (Tab::Copy, Some(copybook)) => &copybook.text_filter,
            _ => &self.text_filter,
        }
    }

    fn active_text_filter_mut(&mut self) -> &mut String {
        match (self.tab, &mut self.copybook) {
            (Tab::Copy, Some(copybook)) => &mut copybook.text_filter,
            _ => &mut self.text_filter,
        }
    }

    /// Takes each selection from the screen when none was chosen yet, and remembers the list
    /// row the chosen task is on while it is shown. Only a move key changes the choice.
    fn sync_selections(&mut self) {
        if let Some(row) = self.selected_index() {
            let shown = self.visible()[row].id.clone();
            if self.selected.is_none() {
                self.selected = Some(shown.clone());
            }
            if self.selected.as_deref() == Some(shown.as_str()) {
                self.selected_row = row;
            }
        }
        if self.chart_selected.is_none() {
            self.chart_selected = self.chart_selected_id();
        }
        if let Some(copybook) = &mut self.copybook {
            copybook.sync_selection();
        }
    }

    fn set_graph(&mut self, graph: Graph) {
        self.order = order::topological(&graph);
        self.ready = ops::ready(&graph).iter().map(|t| t.id.clone()).collect();
        self.graph = graph;
    }

    /// Swaps in a re-read graph. Each selection stays on the task last chosen. When it is not
    /// shown, the list shows the task now on its row and the chart its first box, and the
    /// chosen task is selected again once it is shown.
    pub fn reloaded(&mut self, graph: Graph, clock: String) {
        self.set_graph(graph);
        self.sync_selections();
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

    pub fn chart(&self) -> Chart {
        chart::lay_out(&self.graph, self.hide_finished, self.chart_width.get())
    }

    /// The chart's selected box: the selected task while it is on the chart, else the first box.
    pub fn chart_selected_slot(&self, chart: &Chart) -> Option<usize> {
        if chart.slots.is_empty() {
            return None;
        }
        Some(
            self.chart_selected
                .as_deref()
                .and_then(|id| chart.slot(id))
                .unwrap_or(0),
        )
    }

    pub fn chart_selected_id(&self) -> Option<String> {
        let chart = self.chart();
        let slot = self.chart_selected_slot(&chart)?;
        Some(chart.slots[slot].id.clone())
    }

    #[cfg(test)]
    pub fn chart_select(&mut self, id: &str) {
        self.chart_selected = Some(id.to_owned());
    }

    fn chart_move_along(&mut self, delta: isize) {
        let chart = self.chart();
        let Some(at) = self.chart_selected_slot(&chart) else {
            return;
        };
        let row = &chart.layers[chart.slots[at].layer];
        let index = row
            .iter()
            .position(|s| *s == at)
            .expect("a slot is in its layer");
        let next = index.saturating_add_signed(delta).min(row.len() - 1);
        self.chart_selected = Some(chart.slots[row[next]].id.clone());
    }

    fn chart_move_line(&mut self, delta: isize) {
        let chart = self.chart();
        let Some(at) = self.chart_selected_slot(&chart) else {
            return;
        };
        let line = chart.slots[at].line;
        let Some(target) = line
            .checked_add_signed(delta)
            .filter(|l| *l < chart.lines.len())
        else {
            return;
        };
        let centre = chart.slots[at].centre();
        let nearest = chart.lines[target]
            .iter()
            .min_by_key(|s| chart.slots[**s].centre().abs_diff(centre))
            .expect("a line has boxes");
        self.chart_selected = Some(chart.slots[*nearest].id.clone());
    }

    fn chart_move_to_end(&mut self, last: bool) {
        let chart = self.chart();
        let slot = if last {
            chart.slots.last()
        } else {
            chart.slots.first()
        };
        if let Some(slot) = slot {
            self.chart_selected = Some(slot.id.clone());
        }
    }

    /// Shows the chart's selected task in the Tasks tab, clearing the Tasks filters if they
    /// hide it.
    fn open_in_tasks(&mut self) {
        let Some(id) = self.chart_selected_id() else {
            return;
        };
        self.tab = Tab::Tasks;
        if !self.visible().iter().any(|t| t.id == id) {
            self.state_filter = None;
            self.ready_only = false;
            self.text_filter.clear();
        }
        self.select(&id);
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

    pub fn criteria(&self) -> &[Criterion] {
        &self.graph.criteria
    }

    pub fn selected_criterion_index(&self) -> Option<usize> {
        let count = self.criteria().len();
        (count > 0).then(|| self.criterion_row.min(count - 1))
    }

    pub fn selected_criterion(&self) -> Option<&Criterion> {
        self.criteria().get(self.selected_criterion_index()?)
    }

    fn move_criterion_by(&mut self, delta: isize) {
        if let Some(current) = self.selected_criterion_index() {
            let last = self.criteria().len() - 1;
            self.criterion_row = current.saturating_add_signed(delta).min(last);
        }
    }

    fn cycle_state_filter(&mut self) {
        self.state_filter = match self.state_filter {
            None => Some(STATE_ORDER[0]),
            Some(state) => STATE_ORDER.get(state_rank(state) + 1).copied(),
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
        let quit = if self.typing_filter {
            self.on_filter_key(key);
            false
        } else if self.show_help {
            self.show_help = false;
            key.code == KeyCode::Char('q')
        } else {
            match self.tab {
                Tab::Tasks => self.on_tasks_key(key.code),
                Tab::Chart => self.on_chart_key(key.code),
                Tab::Objective => self.on_objective_key(key.code),
                Tab::Decisions => self.on_decisions_key(key.code),
                Tab::Copy => self.on_copy_key(key.code),
            }
        };
        self.sync_selections();
        quit
    }

    /// Keys every tab shares; returns `Some(quit)` when the key was one of them.
    fn on_common_key(&mut self, code: KeyCode) -> Option<bool> {
        match code {
            KeyCode::Char('q') => return Some(true),
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Tab => self.step_tab(1),
            KeyCode::BackTab => self.step_tab(-1),
            _ => return None,
        }
        Some(false)
    }

    fn on_tasks_key(&mut self, code: KeyCode) -> bool {
        if let Some(quit) = self.on_common_key(code) {
            return quit;
        }
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Home => self.select_row(0),
            KeyCode::End => self.move_by(isize::MAX),
            KeyCode::Char('f') => self.cycle_state_filter(),
            KeyCode::Char('r') => self.ready_only = !self.ready_only,
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Dependencies => Sort::State,
                    Sort::State => Sort::Dependencies,
                };
            }
            KeyCode::Char('/') => self.typing_filter = true,
            KeyCode::Esc => {
                self.text_filter.clear();
                self.state_filter = None;
                self.ready_only = false;
            }
            _ => {}
        }
        false
    }

    fn on_chart_key(&mut self, code: KeyCode) -> bool {
        if let Some(quit) = self.on_common_key(code) {
            return quit;
        }
        match code {
            KeyCode::Char('h') | KeyCode::Left => self.chart_move_along(-1),
            KeyCode::Char('l') | KeyCode::Right => self.chart_move_along(1),
            KeyCode::Char('j') | KeyCode::Down => self.chart_move_line(1),
            KeyCode::Char('k') | KeyCode::Up => self.chart_move_line(-1),
            KeyCode::Home => self.chart_move_to_end(false),
            KeyCode::End => self.chart_move_to_end(true),
            KeyCode::Enter => self.open_in_tasks(),
            KeyCode::Char('d') => self.hide_finished = !self.hide_finished,
            _ => {}
        }
        false
    }

    fn on_decisions_key(&mut self, code: KeyCode) -> bool {
        if let Some(quit) = self.on_common_key(code) {
            return quit;
        }
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_decision_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_decision_by(-1),
            KeyCode::Home => self.decision_row = 0,
            KeyCode::End => self.move_decision_by(isize::MAX),
            _ => {}
        }
        false
    }

    fn on_objective_key(&mut self, code: KeyCode) -> bool {
        if let Some(quit) = self.on_common_key(code) {
            return quit;
        }
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_criterion_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_criterion_by(-1),
            KeyCode::Home => self.criterion_row = 0,
            KeyCode::End => self.move_criterion_by(isize::MAX),
            _ => {}
        }
        false
    }

    fn on_copy_key(&mut self, code: KeyCode) -> bool {
        if let Some(quit) = self.on_common_key(code) {
            return quit;
        }
        match (code, &mut self.copybook) {
            (KeyCode::Char('/'), _) => self.typing_filter = true,
            (code, Some(copybook)) => copybook.on_key(code),
            (_, None) => {}
        }
        false
    }

    fn on_filter_key(&mut self, key: KeyEvent) {
        let chord = key.modifiers.contains(KeyModifiers::CONTROL)
            != key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char(_) if chord => {}
            KeyCode::Esc => {
                self.active_text_filter_mut().clear();
                self.typing_filter = false;
            }
            KeyCode::Enter => self.typing_filter = false,
            KeyCode::Backspace => {
                self.active_text_filter_mut().pop();
            }
            KeyCode::Char(c) => self.active_text_filter_mut().push(c),
            _ => {}
        }
    }
}
