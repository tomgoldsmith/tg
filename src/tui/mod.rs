mod app;
mod chart;
mod chart_view;
mod order;
mod source;
#[cfg(test)]
mod tests;
mod ui;

use std::time::Duration;

use anyhow::Result;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use time::OffsetDateTime;

use crate::store::Store;
use app::App;
use source::Source;

const POLL: Duration = Duration::from_millis(500);

fn clock() -> String {
    let (now, zone) = match OffsetDateTime::now_local() {
        Ok(now) => (now, ""),
        Err(_) => (OffsetDateTime::now_utc(), " UTC"),
    };
    format!(
        "{:02}:{:02}:{:02}{zone}",
        now.hour(),
        now.minute(),
        now.second()
    )
}

/// Opens the read-only viewer on `graph`, or on a graph picked from a list when it is `None`.
/// The terminal is restored on return, on error and on panic.
pub fn run(store: &Store, graph: Option<String>) -> Result<()> {
    let opened = match graph.filter(|g| !g.is_empty()) {
        Some(name) => Some(Source::open(store, &name)?),
        None => None,
    };
    let result = ratatui::try_init()
        .map_err(anyhow::Error::from)
        .and_then(|mut terminal| run_in(&mut terminal, store, opened));
    ratatui::restore();
    result
}

fn run_in<'s>(
    terminal: &mut DefaultTerminal,
    store: &'s Store,
    opened: Option<(Source<'s>, crate::model::Graph)>,
) -> Result<()> {
    let (mut source, graph) = match opened {
        Some(opened) => opened,
        None => match pick(terminal, store)? {
            Some(name) => Source::open(store, &name)?,
            None => return Ok(()),
        },
    };
    let mut app = App::new(graph, clock());
    loop {
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(POLL)?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && app.on_key(key)
        {
            return Ok(());
        }
        match source.poll() {
            Some(Ok(graph)) => app.reloaded(graph, clock()),
            Some(Err(error)) => app.reload_failed(&error),
            None => {}
        }
    }
}

fn pick(terminal: &mut DefaultTerminal, store: &Store) -> Result<Option<String>> {
    let names = store.list()?;
    let dir = store.dir().display().to_string();
    let mut selected = 0usize;
    loop {
        terminal.draw(|frame| ui::draw_picker(frame, &names, selected, &dir))?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        match key.code {
            _ if ctrl_c => return Ok(None),
            KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
            KeyCode::Char('j') | KeyCode::Down => {
                selected = (selected + 1).min(names.len().saturating_sub(1));
            }
            KeyCode::Char('k') | KeyCode::Up => selected = selected.saturating_sub(1),
            KeyCode::Home => selected = 0,
            KeyCode::End => selected = names.len().saturating_sub(1),
            KeyCode::Enter if !names.is_empty() => return Ok(Some(names[selected].clone())),
            _ => {}
        }
    }
}
