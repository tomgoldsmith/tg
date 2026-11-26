use std::collections::{BTreeMap, BTreeSet};

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use crate::model::Graph;
use crate::tui::app::App;
use crate::tui::chart::{BOX_HEIGHT, BOX_WIDTH, Chart, Edge, chain};
use crate::tui::ui::{READY_MARK, state_color};

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// One cell of edge drawing: per edge group (a dep and its lines down), the directions the
/// group leaves the cell in and whether any of its edges there is on the selected chain.
#[derive(Default)]
struct EdgeCell {
    by_group: BTreeMap<String, (u8, bool)>,
}

impl EdgeCell {
    /// The glyph, and whether to draw it bright. Where unrelated lines cross, the vertical one
    /// is drawn unbroken, so it alone decides the brightness.
    fn glyph(&self) -> (char, bool) {
        let all = self.by_group.values().fold(0, |a, (b, _)| a | b);
        let vertical = UP | DOWN;
        let horizontal = LEFT | RIGHT;
        let crossing = all == vertical | horizontal
            && self
                .by_group
                .values()
                .all(|(b, _)| b & vertical == 0 || b & horizontal == 0);
        if crossing {
            let hot = self
                .by_group
                .values()
                .any(|(b, hot)| *hot && b & vertical != 0);
            return ('│', hot);
        }
        let hot = self.by_group.values().any(|(_, hot)| *hot);
        let glyph = match (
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
        };
        (glyph, hot)
    }
}

fn add(
    cells: &mut BTreeMap<(u16, u16), EdgeCell>,
    at: (u16, u16),
    group: &str,
    bits: u8,
    hot: bool,
) {
    let entry = cells
        .entry(at)
        .or_default()
        .by_group
        .entry(group.to_owned())
        .or_default();
    entry.0 |= bits;
    entry.1 |= hot;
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

fn display_width(text: &str) -> usize {
    Span::raw(text).width()
}

/// `text` cut to `width` display columns, ending in `…` when anything was cut. Wide
/// characters count as two columns and are never split.
pub fn cut(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    let room = width.saturating_sub(1);
    let span = Span::raw(text);
    let mut out = String::new();
    let mut used = 0;
    for grapheme in span.styled_graphemes(Style::new()) {
        let w = display_width(grapheme.symbol);
        if used + w > room {
            break;
        }
        out.push_str(grapheme.symbol);
        used += w;
    }
    out.push('…');
    out
}

/// `↑` and as many deps as fit in `width` columns, then `+N` for the rest.
pub fn up_line(deps: &[String], width: usize) -> String {
    for shown in (1..=deps.len()).rev() {
        let mut text = format!("↑ {}", deps[..shown].join(", "));
        if shown < deps.len() {
            text.push_str(&format!(" +{}", deps.len() - shown));
        }
        if display_width(&text) <= width {
            return text;
        }
    }
    let rest = if deps.len() > 1 {
        format!(" +{}", deps.len() - 1)
    } else {
        String::new()
    };
    let first = cut(
        &format!("↑ {}", deps.first().map_or("", String::as_str)),
        width.saturating_sub(display_width(&rest)),
    );
    format!("{first}{rest}")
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
        canvas.set_string(
            x + 1,
            y + 3,
            up_line(deps, inner),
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
        let (glyph, hot) = cell.glyph();
        canvas.set_string(*x, *y, glyph.to_string(), edge_style(hot));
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
    let mut exits: BTreeMap<usize, (u16, bool)> = BTreeMap::new();
    for edge in &chart.edges {
        if let Some(source) = chart.slot(&edge.from) {
            let hot = chain.contains(&edge.from) && chain.contains(&edge.to);
            exits.entry(source).or_insert((edge.out_x, false)).1 |= hot;
        }
    }
    for (source, (x, hot)) in exits {
        let style = if source == selected {
            Look {
                selected: true,
                in_chain: true,
            }
            .border()
        } else {
            edge_style(hot)
        };
        let bottom = chart.slots[source].y + BOX_HEIGHT - 1;
        canvas.set_string(x, bottom, "┬", style);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crossing_takes_its_brightness_from_the_vertical_line() {
        let mut cell = EdgeCell::default();
        cell.by_group.insert("down".into(), (UP | DOWN, false));
        cell.by_group.insert("across".into(), (LEFT | RIGHT, true));
        assert_eq!(cell.glyph(), ('│', false));
        cell.by_group.insert("down".into(), (UP | DOWN, true));
        cell.by_group.insert("across".into(), (LEFT | RIGHT, false));
        assert_eq!(cell.glyph(), ('│', true));
    }

    #[test]
    fn a_join_is_bright_when_any_line_through_it_is() {
        let mut cell = EdgeCell::default();
        cell.by_group.insert("a".into(), (UP | DOWN, false));
        cell.by_group.insert("b".into(), (LEFT | DOWN, true));
        assert_eq!(cell.glyph(), ('┤', true));
    }
}
