use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};

use crate::model::{Graph, State, Task};
use crate::tui::app::App;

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
    let [header, body, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    draw_header(frame, header, app);
    let [list, detail] = split_body(body);
    draw_task_list(frame, list, app);
    draw_task_detail(frame, detail, app);
    draw_status(frame, status, app);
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
    frame.render_widget(Line::from(spans), area);
    frame.render_widget(
        Line::from(format!("{} ", app.loaded)).right_aligned().dim(),
        area,
    );
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let line = match &app.error {
        Some(error) => Line::from(format!(" {error}")).fg(Color::Red),
        None => Line::from(" j/k move · Home/End · q quit").dim(),
    };
    frame.render_widget(line, area);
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
            spans.push(Span::from(format!(": {}", note.text)));
            lines.push(Line::from(spans));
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
