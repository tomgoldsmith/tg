use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::model::{Decision, DecisionStatus, Graph, State, Task};
use crate::tui::app::{App, Sort, Tab};
use crate::tui::chart_view;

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
    if area.width >= SIDE_BY_SIDE_WIDTH {
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(area)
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
        Tab::Chart => chart_view::draw_chart(frame, body, app),
        Tab::Decisions => {
            draw_decision_list(frame, list, app);
            draw_decision_detail(frame, detail, app);
        }
    }
    draw_status(frame, status, app);
    if app.show_help {
        draw_help(frame);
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
    let tabs = Line::from(vec![
        Span::from(" "),
        tab("Tasks".into(), app.tab == Tab::Tasks),
        Span::from(" "),
        tab("Chart".into(), app.tab == Tab::Chart),
        Span::from(" "),
        tab(
            format!("Decisions ({})", app.decisions().len()),
            app.tab == Tab::Decisions,
        ),
    ]);
    frame.render_widget(tabs, area);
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

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let graph = app.graph();
    let mut spans = vec![Span::from(" "), graph.name.clone().bold(), Span::from("  ")];
    for state in STATES {
        let count = graph.tasks.iter().filter(|t| t.state == state).count();
        spans.push(state_span(state));
        spans.push(Span::from(format!(" {count}  ")));
    }
    spans.push(Span::styled(
        format!("{READY_MARK} ready {}", app.ready_count()),
        Style::new().fg(Color::Cyan),
    ));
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
    let line = if app.typing_filter {
        Line::from(vec![
            Span::from(format!(" /{}", app.text_filter)),
            Span::from("▏").fg(Color::Cyan),
            Span::from("  Enter keeps the filter · Esc clears it").dim(),
        ])
    } else if let Some(error) = &app.error {
        Line::from(format!(" {error}")).fg(Color::Red)
    } else {
        let keys = match app.tab {
            Tab::Tasks => {
                " q quit · ? help · Tab next tab · j/k move · f state · r ready only · / filter · Esc clear filters · s sort"
            }
            Tab::Chart => {
                " q quit · ? help · Tab next tab · h/j/k/l move · Enter show in Tasks · d hide done and dropped"
            }
            Tab::Decisions => " q quit · ? help · Tab next tab · j/k move",
        };
        Line::from(keys).dim()
    };
    frame.render_widget(line, area);
}

const HELP: [(&str, &str); 14] = [
    (
        "j / k, ↓ / ↑",
        "move; in the chart, to the nearest box a row down or up",
    ),
    ("h / l, ← / →", "chart: move along a row"),
    ("Home / End", "first / last"),
    ("Tab", "next tab: tasks, chart, decisions"),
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
    ("?", "this help; any key but q closes it"),
    ("q", "quit"),
    (READY_MARK, "ready: todo, and every dep done or dropped"),
];

fn draw_help(frame: &mut Frame) {
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::from(format!(" {key:<14}")).fg(Color::Cyan),
                Span::from(*what),
            ])
        })
        .collect();
    let area = frame.area();
    let width = 86.min(area.width);
    let height = (HELP.len() as u16 + 2).min(area.height);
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
fn first_line(text: &str) -> String {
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

fn field<'a>(label: &str, value: impl Into<Vec<Span<'a>>>) -> Line<'a> {
    let mut spans = vec![Span::from(format!("{label:<11} ")).dim()];
    spans.extend(value.into());
    Line::from(spans)
}

fn text_or_dash(value: Option<&str>) -> Vec<Span<'_>> {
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
    if task.notes.is_empty() {
        lines.push(Line::from("no notes").dim());
    } else {
        lines.push(Line::from("notes, newest first").dim());
        for note in task.notes.iter().rev() {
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
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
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
