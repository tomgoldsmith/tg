use std::collections::BTreeMap;
use std::path::PathBuf;

use ratatui::crossterm::event::KeyCode;

use crate::copy::check::{self, Check};
use crate::copy::model::{Audience, Book, Entry, Proposal, Status};
use crate::copy::root::{self, FilesRoot};

/// The order `f` steps through after "all": the order an entry moves through them.
pub const STATUS_ORDER: [Status; 5] = [
    Status::Draft,
    Status::Proposed,
    Status::Approved,
    Status::Kept,
    Status::Applied,
];

const AUDIENCES: [Audience; 2] = [Audience::Customer, Audience::Staff];

/// What `c` found, with the root it read the file from, or why no root could be used.
#[derive(Debug)]
pub enum CheckRun {
    Done { root: FilesRoot, check: Check },
    NoRoot(String),
}

/// A check run with the entry as it was when checked.
struct Checked {
    entry: Entry,
    run: CheckRun,
}

/// Where `c` resolves the files root from, as the CLI does: `TG_COPY_ROOT`, else the worktree
/// holding `cwd` when it belongs to the book's repo, else the book's root.
struct RootSource {
    given: Option<String>,
    cwd: Option<PathBuf>,
}

impl RootSource {
    /// The process's `TG_COPY_ROOT` and working directory. Unit tests get neither, so a
    /// `TG_COPY_ROOT` in the shell that runs them cannot change what they check.
    fn of_process() -> Self {
        if cfg!(test) {
            return RootSource {
                given: None,
                cwd: None,
            };
        }
        RootSource {
            given: std::env::var("TG_COPY_ROOT").ok(),
            cwd: std::env::current_dir().ok(),
        }
    }
}

/// The Copy tab: a copybook, its filters and the checks run on it.
pub struct Copybook {
    book: Book,
    /// The entry last chosen in the list, kept while a filter or reload hides it.
    selected: Option<String>,
    /// The row the chosen entry was last shown on; the list shows this row while it is hidden.
    selected_row: usize,
    pub status_filter: Option<Status>,
    pub audience_filter: Option<Audience>,
    pub pending_only: bool,
    pub text_filter: String,
    checks: BTreeMap<String, Checked>,
    root_source: RootSource,
    pub error: Option<String>,
}

fn next_of<T: Copy + PartialEq>(order: &[T], current: Option<T>) -> Option<T> {
    match current {
        None => order.first().copied(),
        Some(value) => {
            let at = order.iter().position(|v| *v == value)?;
            order.get(at + 1).copied()
        }
    }
}

fn mentions(entry: &Entry, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    has(&entry.id) || has(&entry.text) || entry.proposals.iter().any(|p| has(&p.text))
}

impl Copybook {
    pub fn new(book: Book) -> Self {
        let mut copybook = Copybook {
            book,
            selected: None,
            selected_row: 0,
            status_filter: None,
            audience_filter: None,
            pending_only: false,
            text_filter: String::new(),
            checks: BTreeMap::new(),
            root_source: RootSource::of_process(),
            error: None,
        };
        copybook.sync_selection();
        copybook
    }

    pub fn book(&self) -> &Book {
        &self.book
    }

    /// Swaps in a re-read book. The selection stays on the entry last chosen, and a check
    /// result stays only while its entry is unchanged.
    pub fn reloaded(&mut self, book: Book) {
        self.checks
            .retain(|id, checked| book.find(id) == Some(&checked.entry));
        self.book = book;
        self.error = None;
        self.sync_selection();
    }

    pub fn reload_failed(&mut self, error: &anyhow::Error) {
        self.error = Some(format!(
            "book reload failed, showing the last good read: {error:#}"
        ));
    }

    pub fn count(&self, status: Status) -> usize {
        self.book
            .entries
            .iter()
            .filter(|e| e.status == status)
            .count()
    }

    /// The entries the list shows, in ID order.
    pub fn visible(&self) -> Vec<&Entry> {
        let needle = self.text_filter.to_lowercase();
        self.book
            .entries
            .iter()
            .filter(|e| self.status_filter.is_none_or(|s| e.status == s))
            .filter(|e| self.audience_filter.is_none_or(|a| e.audience == a))
            .filter(|e| !self.pending_only || e.status == Status::Approved)
            .filter(|e| needle.is_empty() || mentions(e, &needle))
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
            .and_then(|id| visible.iter().position(|e| e.id == id));
        Some(by_id.unwrap_or(self.selected_row.min(visible.len() - 1)))
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        let index = self.selected_index()?;
        self.visible().get(index).copied()
    }

    /// Takes the selection from the screen when none was chosen yet, and remembers the row the
    /// chosen entry is on while it is shown. Only a move key changes the choice.
    pub fn sync_selection(&mut self) {
        if let Some(row) = self.selected_index() {
            let shown = self.visible()[row].id.clone();
            if self.selected.is_none() {
                self.selected = Some(shown.clone());
            }
            if self.selected.as_deref() == Some(shown.as_str()) {
                self.selected_row = row;
            }
        }
    }

    fn select_row(&mut self, row: usize) {
        let ids: Vec<String> = self.visible().iter().map(|e| e.id.clone()).collect();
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
        if let Some(row) = self.visible().iter().position(|e| e.id == id) {
            self.select_row(row);
        }
    }

    #[cfg(test)]
    pub fn check_from(&mut self, given: Option<String>, cwd: Option<PathBuf>) {
        self.root_source = RootSource { given, cwd };
    }

    /// The last check of the entry `id`, while the entry is as it was then.
    pub fn check_of(&self, id: &str) -> Option<&CheckRun> {
        self.checks.get(id).map(|checked| &checked.run)
    }

    /// Looks for the selected entry's text in its file. It reads project files, so it runs only
    /// when asked, never on a reload.
    fn check_selected(&mut self) {
        let Some(entry) = self.selected_entry().cloned() else {
            return;
        };
        let source = &self.root_source;
        let run = match root::files_root_from(
            &self.book.root,
            source.given.clone(),
            source.cwd.as_deref(),
        ) {
            Ok(root) => CheckRun::Done {
                check: check::check(&root.path, &entry.file, &entry.text),
                root,
            },
            Err(error) => CheckRun::NoRoot(format!("{error:#}")),
        };
        self.checks.insert(entry.id.clone(), Checked { entry, run });
    }

    pub fn clear_filters(&mut self) {
        self.status_filter = None;
        self.audience_filter = None;
        self.pending_only = false;
        self.text_filter.clear();
    }

    /// Handles a key the Copy tab owns.
    pub fn on_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Home => self.select_row(0),
            KeyCode::End => self.move_by(isize::MAX),
            KeyCode::Char('f') => self.status_filter = next_of(&STATUS_ORDER, self.status_filter),
            KeyCode::Char('a') => self.audience_filter = next_of(&AUDIENCES, self.audience_filter),
            KeyCode::Char('p') => self.pending_only = !self.pending_only,
            KeyCode::Char('c') => self.check_selected(),
            KeyCode::Esc => self.clear_filters(),
            _ => {}
        }
    }
}

/// The proposal to compare with the current text: the approved one while the entry is
/// approved, else the latest. The flag says which it is.
pub fn compared_proposal(entry: &Entry) -> Option<(&Proposal, bool)> {
    let approved = entry
        .approved
        .filter(|_| entry.status == Status::Approved)
        .and_then(|n| entry.proposal(n));
    match approved {
        Some(p) => Some((p, true)),
        None => entry.proposals.last().map(|p| (p, false)),
    }
}
