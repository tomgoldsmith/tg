mod app;
mod chart;
mod chart_view;
mod copybook;
#[cfg(test)]
mod copybook_tests;
mod copybook_view;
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

use crate::copy::BookStore;
use crate::copy::model::Book;
use crate::model::Graph;
use crate::store::{DocStore, Document, Store};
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

type Opened<'s, D> = Option<(Source<'s, D>, D)>;

fn open<'s, D: Document>(store: &'s DocStore<D>, name: Option<String>) -> Result<Opened<'s, D>> {
    name.filter(|n| !n.is_empty())
        .map(|name| Source::open(store, &name))
        .transpose()
}

/// The copybook `tg view` shows, and where its name came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookChoice {
    None,
    /// `--book`: a book that does not exist is an error.
    Flag(String),
    /// `TG_BOOK`: set for the copy commands, so a book that does not exist is only noted.
    Env(String),
}

/// Whether the viewer starts on the graph picker: no graph was named, and no `--book` was
/// given to show on its own.
fn picks_graph(graph: bool, book: &BookChoice) -> bool {
    !graph && !matches!(book, BookChoice::Flag(name) if !name.is_empty())
}

/// The book to show, or the status-line note saying why `TG_BOOK` was skipped.
fn open_book(books: &BookStore, choice: BookChoice) -> Result<(Opened<'_, Book>, Option<String>)> {
    match choice {
        BookChoice::None => Ok((None, None)),
        BookChoice::Flag(name) => Ok((open(books, Some(name))?, None)),
        BookChoice::Env(name) if !books.path(&name).exists() => {
            Ok((None, Some(format!("TG_BOOK names no book {name}"))))
        }
        BookChoice::Env(name) => Ok((open(books, Some(name))?, None)),
    }
}

/// Opens the read-only viewer on `graph`, `book` or both, or on a graph picked from a list when
/// neither a graph nor `--book` is given. The terminal is restored on return, on error and on
/// panic.
pub fn run(store: &Store, graph: Option<String>, book: BookChoice) -> Result<()> {
    let books = BookStore::new(store.dir());
    let graph = open(store, graph)?;
    let pick = picks_graph(graph.is_some(), &book);
    let (book, note) = open_book(&books, book)?;
    let result = ratatui::try_init()
        .map_err(anyhow::Error::from)
        .and_then(|mut terminal| {
            run_in(
                &mut terminal,
                store,
                Start {
                    graph,
                    pick,
                    book,
                    note,
                },
            )
        });
    ratatui::restore();
    result
}

/// What the viewer opens on.
struct Start<'s, 'b> {
    graph: Opened<'s, Graph>,
    /// Pick a graph from a list first.
    pick: bool,
    book: Opened<'b, Book>,
    /// Shown in the status line.
    note: Option<String>,
}

fn run_in<'s>(
    terminal: &mut DefaultTerminal,
    store: &'s Store,
    start: Start<'s, '_>,
) -> Result<()> {
    let Start {
        graph,
        pick: pick_graph,
        book,
        note,
    } = start;
    let graph = match graph {
        None if pick_graph => match pick(terminal, store)? {
            Some(name) => Some(Source::open(store, &name)?),
            None => return Ok(()),
        },
        graph => graph,
    };
    let (mut graph_source, graph) = graph.unzip();
    let (mut book_source, book) = book.unzip();
    let mut app = match (graph, book) {
        (Some(graph), None) => App::new(graph, clock()),
        (Some(graph), Some(book)) => App::new(graph, clock()).with_book(book),
        (None, Some(book)) => App::book_only(book, clock()),
        (None, None) => unreachable!("a graph is picked when no --book is given"),
    };
    app.note = note;
    loop {
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(POLL)?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && app.on_key(key)
        {
            return Ok(());
        }
        match graph_source.as_mut().and_then(Source::poll) {
            Some(Ok(graph)) => app.reloaded(graph, clock()),
            Some(Err(error)) => app.reload_failed(&error),
            None => {}
        }
        match book_source.as_mut().and_then(Source::poll) {
            Some(Ok(book)) => app.book_reloaded(book, clock()),
            Some(Err(error)) => app.book_reload_failed(&error),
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
