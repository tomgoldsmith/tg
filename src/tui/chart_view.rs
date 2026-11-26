use std::collections::{BTreeMap, BTreeSet};

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::model::Graph;
use crate::tui::app::App;
use crate::tui::chart::{BOX_HEIGHT, BOX_WIDTH, Chart, Edge, chain};
use crate::tui::ui::{READY_MARK, state_color};

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// One cell of edge drawing: the directions each edge group leaves it in, and whether any
/// edge through it is on the selected chain.
#[derive(Default)]
struct EdgeCell {
    by_group: BTreeMap<String, u8>,
    hot: bool,
}

impl EdgeCell {
    fn glyph(&self) -> char {
        let all = self.by_group.values().fold(0, |a, b| a | b);
        let vertical = UP | DOWN;
        let horizontal = LEFT | RIGHT;
        let crossing = all == vertical | horizontal
            && self
                .by_group
                .values()
                .all(|b| b & vertical == 0 || b & horizontal == 0);
        if crossing {
            return '│';
        }
        match (
            all & UP != 0,
            all & DOWN != 0,
            all & LEFT != 0,
            all & RIGHT != 0,
        ) {
            (true, true, true, true) => '┼',
            (true, true, false, true) => '├',
            (true, true, true, false) => '┤',
            (false, true, true, true) => '┬',
            (true, false, true, true) => '┴',
            (false, true, false, true) => '┌',
            (false, true, true, false) => '┐',
            (true, false, false, true) => '└',
            (true, false, true, false) => '┘',
            (_, _, false, false) => '│',
            _ => '─',
        }
    }
}

fn add(
    cells: &mut BTreeMap<(u16, u16), EdgeCell>,
    at: (u16, u16),
    group: &str,
    bits: u8,
    hot: bool,
) {
    let cell = cells.entry(at).or_default();
    *cell.by_group.entry(group.to_owned()).or_default() |= bits;
    cell.hot |= hot;
}

fn route(cells: &mut BTreeMap<(u16, u16), EdgeCell>, edge: &Edge, hot: bool) {
    let group = edge.from.as_str();
    for y in edge.top..edge.track {
        add(cells, (edge.out_x, y), group, UP | DOWN, hot);
    }
    let toward = if edge.in_x > edge.out_x { RIGHT } else { LEFT };
    let back = if toward == RIGHT { LEFT } else { RIGHT };
    add(cells, (edge.out_x, edge.track), group, UP | toward, hot);
    let (low, high) = (edge.out_x.min(edge.in_x), edge.out_x.max(edge.in_x));
    for x in low + 1..high {
        add(cells, (x, edge.track), group, LEFT | RIGHT, hot);
    }
    add(cells, (edge.in_x, edge.track), group, back | DOWN, hot);
    for y in edge.track + 1..edge.arrow {
        add(cells, (edge.in_x, y), group, UP | DOWN, hot);
    }
}

fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

struct Look {
    selected: bool,
    in_chain: bool,
}

impl Look {
    fn style(&self, base: Style) -> Style {
        if self.in_chain {
            base
        } else {
            base.add_modifier(Modifier::DIM)
        }
    }

    fn border(&self) -> Style {
        if self.selected {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            self.style(Style::new())
        }
    }
}

fn draw_box(canvas: &mut Buffer, app: &App, chart: &Chart, slot: usize, look: &Look) {
    let slot = &chart.slots[slot];
    let task = app.graph().find(&slot.id).expect("slots are tasks");
    let inner = usize::from(BOX_WIDTH - 2);
    let (x, y) = (slot.x, slot.y);
    let border = look.border();
    let edge = "─".repeat(inner);
    canvas.set_string(x, y, format!("┌{edge}┐"), border);
    canvas.set_string(x, y + BOX_HEIGHT - 1, format!("└{edge}┘"), border);
    for row in 1..BOX_HEIGHT - 1 {
        canvas.set_string(x, y + row, "│", border);
        canvas.set_string(x + BOX_WIDTH - 1, y + row, "│", border);
    }
    let state = task.state.as_str();
    let id_width = inner - 2 - state.len() - 1;
    let mark = if app.is_ready(&task.id) {
        READY_MARK
    } else {
        " "
    };
    canvas.set_string(x + 1, y + 1, mark, look.style(Style::new().fg(Color::Cyan)));
    canvas.set_string(
        x + 3,
        y + 1,
        cut(&task.id, id_width),
        look.style(Style::new().add_modifier(Modifier::BOLD)),
    );
    canvas.set_string(
        x + BOX_WIDTH - 1 - state.len() as u16,
        y + 1,
        state,
        look.style(Style::new().fg(state_color(task.state))),
    );
    canvas.set_string(
        x + 1,
        y + 2,
        cut(&task.title, inner),
        look.style(Style::new()),
    );
    if let Some(deps) = chart.undrawn.get(&task.id) {
        let text = format!("↑ {}", deps.join(", "));
        canvas.set_string(
            x + 1,
            y + 3,
            cut(&text, inner),
            look.style(Style::new().fg(Color::DarkGray)),
        );
    }
}

fn paint(app: &App, chart: &Chart, selected: usize, width: u16) -> Buffer {
    let mut canvas = Buffer::empty(Rect::new(0, 0, width, chart.height.max(1)));
    let graph: &Graph = app.graph();
    let chain: BTreeSet<String> = chain(graph, &chart.slots[selected].id);
    let mut cells: BTreeMap<(u16, u16), EdgeCell> = BTreeMap::new();
    let mut arrows: BTreeMap<(u16, u16), bool> = BTreeMap::new();
    for edge in &chart.edges {
        let hot = chain.contains(&edge.from) && chain.contains(&edge.to);
        route(&mut cells, edge, hot);
        *arrows.entry((edge.in_x, edge.arrow)).or_default() |= hot;
    }
    let edge_style = |hot: bool| {
        if hot {
            Style::new()
        } else {
            Style::new().add_modifier(Modifier::DIM)
        }
    };
    for ((x, y), cell) in &cells {
        canvas.set_string(*x, *y, cell.glyph().to_string(), edge_style(cell.hot));
    }
    for ((x, y), hot) in &arrows {
        canvas.set_string(*x, *y, "▼", edge_style(*hot));
    }
    for (i, slot) in chart.slots.iter().enumerate() {
        let look = Look {
            selected: i == selected,
            in_chain: chain.contains(&slot.id),
        };
        draw_box(&mut canvas, app, chart, i, &look);
    }
    for edge in &chart.edges {
        if let Some(source) = chart.slot(&edge.from) {
            let hot = chain.contains(&edge.from) && chain.contains(&edge.to);
            let bottom = chart.slots[source].y + BOX_HEIGHT - 1;
            let style = if chart.slots[source].id == chart.slots[selected].id {
                Look {
                    selected: true,
                    in_chain: true,
                }
                .border()
            } else {
                edge_style(hot)
            };
            canvas.set_string(edge.out_x, bottom, "┬", style);
        }
    }
    canvas
}

pub fn draw_chart(frame: &mut Frame, area: Rect, app: &App) {
    let inner_width = area.width.saturating_sub(2);
    app.chart_width.set(inner_width);
    let chart = app.chart();
    let mut block = Block::bordered().title(format!(" Chart ({}) ", chart.slots.len()));
    let Some(selected) = app.chart_selected_slot(&chart) else {
        let empty = if app.hide_finished {
            " nothing left: every task is done or dropped"
        } else {
            " no tasks to chart"
        };
        frame.render_widget(Paragraph::new(empty).block(block), area);
        return;
    };
    let slot = &chart.slots[selected];
    if let Some(task) = app.graph().find(&slot.id) {
        block = block.title_bottom(Line::from(format!(" {}  {} ", task.id, task.title)));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let view_height = inner.height;
    let mut scroll = app.chart_scroll.get();
    if slot.y < scroll {
        scroll = slot.y;
    } else if slot.y + BOX_HEIGHT > scroll + view_height {
        scroll = (slot.y + BOX_HEIGHT).saturating_sub(view_height);
    }
    scroll = scroll.min(chart.height.saturating_sub(view_height));
    app.chart_scroll.set(scroll);

    let canvas = paint(app, &chart, selected, inner.width);
    let screen = frame.buffer_mut();
    for row in 0..view_height.min(chart.height.saturating_sub(scroll)) {
        for col in 0..inner.width {
            screen[(inner.x + col, inner.y + row)] = canvas[(col, scroll + row)].clone();
        }
    }
}
