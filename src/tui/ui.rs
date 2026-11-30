use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::model::{
    Criterion, CriterionStatus, Decision, DecisionStatus, Graph, Note, State, Task,
};
use crate::tui::app::{App, Sort, Tab};
use crate::tui::{chart_view, copybook_view};

/// Below this width the list sits above the detail instead of beside it.
const SIDE_BY_SIDE_WIDTH: u16 = 100;
pub const READY_MARK: &str = "●";
const STATES: [State; 6] = [
    State::Todo,
    State::InProgress,
    State::Review,
    State::Blocked,
    State::Done,
    State::Dropped,
];

pub fn state_color(state: State) -> Color {
    match state {
        State::Todo => Color::Reset,
        State::InProgress => Color::Yellow,
        State::Review => Color::Magenta,
        State::Blocked => Color::Red,
        State::Done => Color::Green,
        State::Dropped => Color::DarkGray,
    }
}

fn state_span(state: State) -> Span<'static> {
    Span::styled(state.as_str(), Style::new().fg(state_color(state)))
}

pub fn split_body(area: Rect) -> [Rect; 2] {
    split_body_at(area, 40)
}

/// The list and detail panes, with the list `list_percent` of the width when side by side.
pub fn split_body_at(area: Rect, list_percent: u16) -> [Rect; 2] {
    if area.width >= SIDE_BY_SIDE_WIDTH {
        Layout::horizontal([
            Constraint::Percentage(list_percent),
            Constraint::Percentage(100 - list_percent),
        ])
        .areas(area)
    } else {
        Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(area)
    }
}

pub fn draw(frame: &mut Frame, app: &App) {
    let [header, tabs, body, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    draw_header(frame, header, app);
    draw_tabs(frame, tabs, app);
    let [list, detail] = split_body(body);
    match app.tab {
        Tab::Tasks => {
            draw_task_list(frame, list, app);
            draw_task_detail(frame, detail, app);
        }
        Tab::Objective => draw_objective(frame, body, app),
        Tab::Chart => chart_view::draw_chart(frame, body, app),
        Tab::Decisions => {
            draw_decision_list(frame, list, app);
            draw_decision_detail(frame, detail, app);
        }
        Tab::Copy => {
            if let Some(copybook) = app.copybook() {
                copybook_view::draw(frame, body, copybook);
            }
        }
    }
    draw_status(frame, status, app);
    if app.show_help {
        draw_help(frame, app);
    }
}

fn draw_tabs(frame: &mut Frame, area: Rect, app: &App) {
    let tab = |label: String, active: bool| {
        if active {
            Span::from(format!(" {label} ")).reversed()
        } else {
            Span::from(format!(" {label} ")).dim()
        }
    };
    let mut spans = Vec::new();
    for shown in app.tabs() {
        let label = match shown {
            Tab::Tasks => "Tasks".to_owned(),
            Tab::Objective => objective_label(app.graph()),
            Tab::Chart => "Chart".to_owned(),
            Tab::Decisions => format!("Decisions ({})", app.decisions().len()),
            Tab::Copy => format!(
                "Copy ({})",
                app.copybook().map_or(0, |c| c.book().entries.len())
            ),
        };
        spans.push(Span::from(" "));
        spans.push(tab(label, app.tab == *shown));
    }
    frame.render_widget(Line::from(spans), area);
    if app.tab == Tab::Copy
        && let Some(copybook) = app.copybook()
    {
        frame.render_widget(
            Line::from(format!("{} ", copybook_view::filters(copybook)))
                .right_aligned()
                .dim(),
            area,
        );
    }
    if app.tab == Tab::Chart && app.hide_finished {
        frame.render_widget(
            Line::from("done and dropped hidden ").right_aligned().dim(),
            area,
        );
    }
    if app.tab == Tab::Tasks {
        let mut view = vec![
            match app.sort {
                Sort::Dependencies => "sort: dependencies".to_owned(),
                Sort::State => "sort: state".to_owned(),
            },
            format!("state: {}", app.state_filter.map_or("all", |s| s.as_str())),
        ];
        if app.ready_only {
            view.push("ready only".to_owned());
        }
        if !app.text_filter.is_empty() {
            view.push(format!("filter: {}", app.text_filter));
        }
        frame.render_widget(
            Line::from(format!("{} ", view.join(" · ")))
                .right_aligned()
                .dim(),
            area,
        );
    }
}

fn graph_counts(app: &App) -> Vec<Span<'_>> {
    let graph = app.graph();
    let mut spans = vec![Span::from(" "), graph.name.clone().bold()];
    if let Some(prefix) = &graph.prefix {
        spans.push(Span::from(format!(" {prefix}-NN")).dim());
    }
    spans.push(Span::from("  "));
    for state in STATES {
        let count = graph.tasks.iter().filter(|t| t.state == state).count();
        spans.push(state_span(state));
        spans.push(Span::from(format!(" {count}  ")));
    }
    spans.push(Span::styled(
        format!("{READY_MARK} ready {}", app.ready_count()),
        Style::new().fg(Color::Cyan),
    ));
    let live = graph.live_criteria().count();
    if graph.is_done() {
        spans.push(Span::styled(
            format!("  ✓ done, {live}/{live} criteria met"),
            Style::new().fg(Color::Green),
        ));
    } else if live > 0 {
        let met = graph
            .live_criteria()
            .filter(|c| c.status == CriterionStatus::Met)
            .count();
        spans.push(Span::from(format!("  ◎ {met}/{live} criteria met")));
    }
    spans
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let spans = match (app.tab, app.copybook()) {
        (Tab::Copy, Some(copybook)) => copybook_view::counts(copybook),
        _ => graph_counts(app),
    };
    let loaded = format!(" {} ", app.loaded);
    let [counts, clock] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(loaded.chars().count() as u16),
    ])
    .areas(area);
    frame.render_widget(Line::from(spans), counts);
    frame.render_widget(Line::from(loaded).dim(), clock);
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let errors = app.errors();
    let line = if app.typing_filter {
        Line::from(vec![
            Span::from(format!(" /{}", app.active_text_filter())),
            Span::from("▏").fg(Color::Cyan),
            Span::from("  Enter keeps the filter · Esc clears it").dim(),
        ])
    } else if !errors.is_empty() {
        Line::from(format!(" {}", errors.join(" · "))).fg(Color::Red)
    } else {
        let common = if app.tabs().len() > 1 {
            " q quit · ? help · Tab next tab"
        } else {
            " q quit · ? help"
        };
        let keys = match app.tab {
            Tab::Tasks => {
                " · j/k move · f state · r ready only · / filter · Esc clear filters · s sort"
            }
            Tab::Chart => " · h/j/k/l move · Enter show in Tasks · d hide done and dropped",
            Tab::Objective | Tab::Decisions => " · j/k move",
            Tab::Copy => {
                " · j/k move · f status · a audience · p pending only · / filter · Esc clear filters · c check"
            }
        };
        let keys = Span::from(format!("{common}{keys}")).dim();
        match &app.note {
            Some(note) => Line::from(vec![
                Span::from(format!(" {note} ·")).fg(Color::Yellow),
                keys,
            ]),
            None => Line::from(keys),
        }
    };
    frame.render_widget(line, area);
}

const GRAPH_HELP: [(&str, &str); 7] = [
    (
        "f",
        "state filter: all, in_progress, review, blocked, todo, done, dropped",
    ),
    ("r", "show only ready tasks"),
    ("/", "filter on ID and title; Enter keeps it, Esc clears it"),
    ("Esc", "clear every filter: text, state and ready only"),
    (
        "s",
        "sort by dependencies, or by state in the order f steps through",
    ),
    ("Enter", "chart: show the selected task in the Tasks tab"),
    ("d", "chart: hide done and dropped tasks"),
];

const COPY_HELP: [(&str, &str); 6] = [
    (
        "f",
        "copy: status filter: all, draft, proposed, approved, kept, applied",
    ),
    ("a", "copy: audience filter: all, customer, staff"),
    ("p", "copy: show only approved entries, pending apply"),
    (
        "/",
        "copy: filter on ID, current text and proposals; Enter keeps it",
    ),
    (
        "Esc",
        "copy: clear every filter: text, status, audience, pending",
    ),
    ("c", "copy: look for the selected entry's text in its file"),
];

fn help_rows(app: &App) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    if app.has_graph() {
        rows.push((
            "j / k, ↓ / ↑",
            "move; in the chart, to the nearest box a row down or up".to_owned(),
        ));
        rows.push(("h / l, ← / →", "chart: move along a row".to_owned()));
    } else {
        rows.push(("j / k, ↓ / ↑", "move".to_owned()));
    }
    rows.push(("Home / End", "first / last".to_owned()));
    if app.tabs().len() > 1 {
        let names: Vec<&str> = app
            .tabs()
            .iter()
            .map(|tab| match tab {
                Tab::Tasks => "tasks",
                Tab::Objective => "objective",
                Tab::Chart => "chart",
                Tab::Decisions => "decisions",
                Tab::Copy => "copy",
            })
            .collect();
        rows.push(("Tab", format!("next tab: {}", names.join(", "))));
    }
    if app.has_graph() {
        rows.extend(GRAPH_HELP.iter().map(|(k, w)| (*k, (*w).to_owned())));
    }
    if app.copybook().is_some() {
        rows.extend(COPY_HELP.iter().map(|(k, w)| (*k, (*w).to_owned())));
    }
    rows.push(("?", "this help; any key but q closes it".to_owned()));
    rows.push(("q", "quit".to_owned()));
    if app.has_graph() {
        rows.push((
            READY_MARK,
            "ready: todo, and every dep done or dropped".to_owned(),
        ));
    }
    rows
}

fn draw_help(frame: &mut Frame, app: &App) {
    let rows = help_rows(app);
    let lines: Vec<Line> = rows
        .iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::from(format!(" {key:<14}")).fg(Color::Cyan),
                Span::from(what.as_str()),
            ])
        })
        .collect();
    let area = frame.area();
    let width = 86.min(area.width);
    let height = (rows.len() as u16 + 2).min(area.height);
    let popup = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" Keys ")),
        popup,
    );
}

/// The first line of a multi-line text, with `…` when more lines follow.
pub fn first_line(text: &str) -> String {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    if lines.next().is_some() {
        format!("{first} …")
    } else {
        first.to_owned()
    }
}

fn decision_item(decision: &Decision) -> ListItem<'_> {
    let line = Line::from(vec![
        Span::from(format!("{:<4} ", decision.id)),
        Span::from(format!("{:<12} ", decision.status.as_str())),
        Span::from(first_line(&decision.text)),
    ]);
    match decision.status {
        DecisionStatus::LiveDefault => ListItem::new(line.fg(Color::Yellow).bold()),
        DecisionStatus::Ruled => ListItem::new(line),
    }
}

fn draw_decision_list(frame: &mut Frame, area: Rect, app: &App) {
    let decisions = app.decisions();
    let block = Block::bordered().title(format!(" Decisions ({}) ", decisions.len()));
    if decisions.is_empty() {
        frame.render_widget(Paragraph::new(" no decisions yet").block(block), area);
        return;
    }
    let list = List::new(decisions.iter().map(decision_item))
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(app.selected_decision_index());
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_decision_detail(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title(" Detail ");
    let Some(decision) = app.selected_decision() else {
        frame.render_widget(block, area);
        return;
    };
    let status = match decision.status {
        DecisionStatus::LiveDefault => Span::from("live-default").fg(Color::Yellow).bold(),
        DecisionStatus::Ruled => Span::from("ruled"),
    };
    let mut lines = vec![
        Line::from(decision.id.as_str().bold()),
        Line::default(),
        field("status", vec![status]),
        field("by", text_or_dash(Some(&decision.by))),
        field("at", text_or_dash(Some(&decision.at))),
        field("ruled by", text_or_dash(decision.ruled_by.as_deref())),
        field("ruled at", text_or_dash(decision.ruled_at.as_deref())),
        field("tasks", task_refs(app.graph(), &decision.tasks)),
        Line::default(),
    ];
    lines.extend(Text::from(decision.text.as_str()).lines);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// The tab's label: met criteria out of those that count, or done once they are all met.
fn objective_label(graph: &Graph) -> String {
    let live = graph.live_criteria().count();
    let met = graph
        .live_criteria()
        .filter(|c| c.status == CriterionStatus::Met)
        .count();
    if graph.is_done() {
        "Objective ✓".to_owned()
    } else if live == 0 {
        "Objective".to_owned()
    } else {
        format!("Objective ({met}/{live})")
    }
}

fn criterion_status_span(status: CriterionStatus) -> Span<'static> {
    let span = Span::from(status.as_str());
    match status {
        CriterionStatus::Open => span,
        CriterionStatus::Met => span.fg(Color::Green),
        CriterionStatus::Dropped => span.fg(Color::DarkGray),
    }
}

/// The objective and whether the graph is done above, the criteria and their detail below.
fn draw_objective(frame: &mut Frame, area: Rect, app: &App) {
    let graph = app.graph();
    let objective = match &graph.objective {
        Some(text) => Line::from(text.as_str()),
        None => Line::from("no objective; set one with `tg objective <text>`").dim(),
    };
    let live = graph.live_criteria().count();
    let open = graph
        .live_criteria()
        .filter(|c| c.status == CriterionStatus::Open)
        .count();
    let verdict = if graph.is_done() {
        Line::from("done: every criterion is met").fg(Color::Green)
    } else if live == 0 {
        Line::from("not done: no criteria to meet; add one with `tg criterion add <text>`").dim()
    } else {
        Line::from(format!("not done: {open} of {live} criteria open")).fg(Color::Yellow)
    };
    let inner = area.width.saturating_sub(2).max(1) as usize;
    let objective_rows = graph
        .objective
        .as_deref()
        .map_or(1, |t| t.chars().count().div_ceil(inner).max(1))
        .min(4) as u16;
    let [top, rest] =
        Layout::vertical([Constraint::Length(objective_rows + 4), Constraint::Min(0)]).areas(area);
    frame.render_widget(
        Paragraph::new(Text::from(vec![objective, Line::default(), verdict]))
            .block(Block::bordered().title(" Objective "))
            .wrap(Wrap { trim: false }),
        top,
    );
    let [list, detail] = split_body(rest);
    draw_criterion_list(frame, list, app);
    draw_criterion_detail(frame, detail, app);
}

fn criterion_item(criterion: &Criterion) -> ListItem<'_> {
    let status = criterion_status_span(criterion.status);
    let pad = " ".repeat(8 - criterion.status.as_str().len());
    let line = Line::from(vec![
        Span::from(format!("{:<4} ", criterion.id)),
        status,
        Span::from(pad),
        Span::from(first_line(&criterion.text)),
    ]);
    match criterion.status {
        CriterionStatus::Dropped => ListItem::new(line.dim()),
        CriterionStatus::Open | CriterionStatus::Met => ListItem::new(line),
    }
}

fn draw_criterion_list(frame: &mut Frame, area: Rect, app: &App) {
    let criteria = app.criteria();
    let block = Block::bordered().title(format!(" Criteria ({}) ", criteria.len()));
    if criteria.is_empty() {
        frame.render_widget(Paragraph::new(" no criteria yet").block(block), area);
        return;
    }
    let list = List::new(criteria.iter().map(criterion_item))
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(app.selected_criterion_index());
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_criterion_detail(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title(" Detail ");
    let Some(criterion) = app.selected_criterion() else {
        frame.render_widget(block, area);
        return;
    };
    let mut lines = vec![
        Line::from(criterion.id.as_str().bold()),
        Line::default(),
        field("status", vec![criterion_status_span(criterion.status)]),
        field("added by", text_or_dash(criterion.by.as_deref())),
        field("added at", text_or_dash(Some(&criterion.at))),
    ];
    match criterion.status {
        CriterionStatus::Open => {}
        CriterionStatus::Met => {
            lines.push(field(
                "met by",
                text_or_dash(criterion.closed_by.as_deref()),
            ));
            lines.push(field(
                "met at",
                text_or_dash(criterion.closed_at.as_deref()),
            ));
            lines.push(field("evidence", text_or_dash(criterion.note.as_deref())));
        }
        CriterionStatus::Dropped => {
            lines.push(field(
                "dropped by",
                text_or_dash(criterion.closed_by.as_deref()),
            ));
            lines.push(field(
                "dropped at",
                text_or_dash(criterion.closed_at.as_deref()),
            ));
            lines.push(field("reason", text_or_dash(criterion.note.as_deref())));
        }
    }
    lines.push(Line::default());
    lines.extend(Text::from(criterion.text.as_str()).lines);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn task_item<'a>(app: &App, task: &'a Task, id_width: usize) -> ListItem<'a> {
    let mark = if app.is_ready(&task.id) {
        Span::styled(format!("{READY_MARK} "), Style::new().fg(Color::Cyan))
    } else {
        Span::from("  ")
    };
    ListItem::new(Line::from(vec![
        mark,
        Span::from(format!("{:<id_width$}  ", task.id)),
        Span::styled(
            format!("{:<11} ", task.state.as_str()),
            Style::new().fg(state_color(task.state)),
        ),
        Span::from(task.title.as_str()),
    ]))
}

fn draw_task_list(frame: &mut Frame, area: Rect, app: &App) {
    let tasks = app.visible();
    let block = Block::bordered().title(format!(" Tasks ({}) ", tasks.len()));
    if tasks.is_empty() {
        frame.render_widget(Paragraph::new(" no tasks to show").block(block), area);
        return;
    }
    let id_width = tasks
        .iter()
        .map(|t| t.id.chars().count())
        .max()
        .unwrap_or(0);
    let items: Vec<ListItem> = tasks.iter().map(|t| task_item(app, t, id_width)).collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(app.selected_index());
    frame.render_stateful_widget(list, area, &mut state);
}

pub fn field<'a>(label: &str, value: impl Into<Vec<Span<'a>>>) -> Line<'a> {
    let mut spans = vec![Span::from(format!("{label:<11} ")).dim()];
    spans.extend(value.into());
    Line::from(spans)
}

pub fn text_or_dash(value: Option<&str>) -> Vec<Span<'_>> {
    vec![match value {
        Some(text) => Span::from(text),
        None => Span::from("—").dim(),
    }]
}

fn task_refs<'a>(graph: &'a Graph, ids: &[String]) -> Vec<Span<'a>> {
    if ids.is_empty() {
        return vec![Span::from("none").dim()];
    }
    let mut spans = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            spans.push(Span::from(", "));
        }
        spans.push(Span::from(format!("{id} (")));
        match graph.find(id) {
            Some(task) => spans.push(state_span(task.state)),
            None => spans.push(Span::from("missing").fg(Color::Red)),
        }
        spans.push(Span::from(")"));
    }
    spans
}

fn draw_task_detail(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title(" Detail ");
    let Some(task) = app.selected_task() else {
        frame.render_widget(block, area);
        return;
    };
    let graph = app.graph();
    let mut state = vec![state_span(task.state)];
    if app.is_ready(&task.id) {
        state.push(Span::styled(
            format!("  {READY_MARK} ready"),
            Style::new().fg(Color::Cyan),
        ));
    }
    let pr = task.pr.map(|n| format!("#{n}"));
    let dependents = graph.dependents(&task.id);
    let mut lines = vec![
        Line::from(vec![
            task.id.as_str().bold(),
            Span::from("  "),
            task.title.as_str().bold(),
        ]),
        Line::default(),
        field("state", state),
        field("owner", text_or_dash(task.owner.as_deref())),
        field("repo", text_or_dash(task.repo.as_deref())),
        field("branch", text_or_dash(task.branch.as_deref())),
        field("worktree", text_or_dash(task.worktree.as_deref())),
        field("head", text_or_dash(task.head.as_deref())),
        field("pr", text_or_dash(pr.as_deref())),
        field("deps", task_refs(graph, &task.deps)),
        field("dependents", task_refs(graph, &dependents)),
        field("created", text_or_dash(Some(&task.created_at))),
        field("updated", text_or_dash(Some(&task.updated_at))),
        Line::default(),
    ];
    if let Some(brief) = &task.brief {
        lines.push(Line::from("Brief").bold());
        lines.extend(Text::from(brief.as_str()).lines);
        lines.push(Line::default());
    }
    lines.extend(note_lines(&task.notes));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Notes newest first, a row per line of each, or "no notes".
pub fn note_lines(notes: &[Note]) -> Vec<Line<'_>> {
    if notes.is_empty() {
        return vec![Line::from("no notes").dim()];
    }
    let mut lines = vec![Line::from("notes, newest first").dim()];
    for note in notes.iter().rev() {
        let mut spans = vec![Span::from(note.at.as_str()).dim()];
        if let Some(by) = &note.by {
            spans.push(Span::from(format!(" {by}")).fg(Color::Cyan));
        }
        let mut text = Text::from(note.text.as_str()).lines.into_iter();
        spans.push(Span::from(": "));
        spans.extend(text.next().map(|l| l.spans).unwrap_or_default());
        lines.push(Line::from(spans));
        lines.extend(text);
    }
    lines
}

pub fn draw_picker(frame: &mut Frame, names: &[String], selected: usize, dir: &str) {
    let block = Block::bordered().title(" Pick a graph: Enter opens, q quits ");
    if names.is_empty() {
        frame.render_widget(
            Paragraph::new(format!(
                " no graphs in {dir}; create one with `tg init <name>`"
            ))
            .block(block),
            frame.area(),
        );
        return;
    }
    let items: Vec<ListItem> = names.iter().map(|n| ListItem::new(n.as_str())).collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(list, frame.area(), &mut state);
}
