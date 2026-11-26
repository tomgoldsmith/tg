pub(crate) mod check;
pub mod model;
mod placeholder;
pub(crate) mod render;
pub(crate) mod root;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::cli::{CopyCommand, EntryChanges, EntryField};
use crate::model::{Note, now, validate_name};
use crate::store::DocStore;
use crate::{Output, to_json};
use model::{Book, Entry, NewEntry, Proposal, Status, relative_file};

/// The copybooks in `$TG_HOME`, one `<book>.copy.json` each.
pub type BookStore = DocStore<Book>;

fn selected_book(book: Option<String>) -> Result<String> {
    let Some(name) = book.filter(|b| !b.is_empty()) else {
        bail!("no book selected: pass --book <name> or set TG_BOOK");
    };
    validate_name("book name", &name)?;
    Ok(name)
}

/// The root as stored: canonical, so `..` and symlinks are resolved.
fn absolute_root(root: Option<String>) -> Result<String> {
    let given = root.unwrap_or_else(|| ".".to_owned());
    let absolute = std::path::absolute(&given)
        .with_context(|| format!("cannot make the root path {given} absolute"))?;
    if !absolute.is_dir() {
        bail!("the root {} is not a directory", absolute.display());
    }
    let absolute = absolute
        .canonicalize()
        .with_context(|| format!("cannot resolve the root path {}", absolute.display()))?;
    match absolute.into_os_string().into_string() {
        Ok(absolute) => Ok(absolute),
        Err(absolute) => bail!("the root path {} is not UTF-8", absolute.display()),
    }
}

fn non_empty(what: &str, text: String) -> Result<String> {
    if text.is_empty() {
        bail!("the {what} is empty: give the wording");
    }
    Ok(text)
}

fn validate_task(task: Option<String>) -> Result<Option<String>> {
    if let Some(task) = &task {
        validate_name("task ID", task)?;
    }
    Ok(task)
}

pub fn run(book: Option<String>, command: CopyCommand) -> Result<Output> {
    let store = BookStore::from_env()?;
    match command {
        CopyCommand::Init { name, root } => {
            validate_name("book name", &name)?;
            let root = absolute_root(root)?;
            let book = store.create_new(Book::new(&name, &root))?;
            let path = store.path(&name);
            Ok(Output::new(
                to_json(&book),
                format!("created book {name} for {root} at {}", path.display()),
            ))
        }
        CopyCommand::Books => {
            let names = store.list()?;
            let human = if names.is_empty() {
                format!("no books in {}", store.dir().display())
            } else {
                names.join("\n")
            };
            Ok(Output::new(json!(names), human))
        }
        command => {
            let name = selected_book(book)?;
            run_on_book(&store, &name, command)
        }
    }
}

fn run_on_book(store: &BookStore, name: &str, command: CopyCommand) -> Result<Output> {
    match command {
        CopyCommand::Init { .. } | CopyCommand::Books => unreachable!("handled without a book"),
        CopyCommand::Add {
            id,
            text,
            file,
            kind,
            audience,
            task,
            note,
        } => {
            validate_name("entry ID", &id)?;
            let text = non_empty("text", text)?;
            let task = validate_task(task)?;
            let entry = store.update(name, |book| {
                if book.find(&id).is_some() {
                    bail!("entry {id} already exists in book {name}");
                }
                let file = relative_file(&file, &book.root)?;
                let mut entry = Entry::new(NewEntry {
                    id: id.clone(),
                    text,
                    file,
                    kind,
                    audience,
                });
                entry.task = task;
                if let Some(text) = note {
                    entry.notes.push(Note {
                        at: entry.created_at.clone(),
                        by: None,
                        text,
                    });
                }
                book.entries.push(entry.clone());
                Ok(entry)
            })?;
            Ok(Output::new(to_json(&entry), format!("added {id}")))
        }
        CopyCommand::Set { id, changes } => {
            let entry = store.update(name, |book| {
                let root = book.root.clone();
                let entry = book.entry_mut(&id)?;
                apply_changes(entry, changes, &root)?;
                Ok(entry.clone())
            })?;
            Ok(Output::new(to_json(&entry), format!("updated {id}")))
        }
        CopyCommand::List {
            statuses,
            audience,
            kind,
            task,
            file,
        } => {
            let book = store.read(name)?;
            let file = file.map(|f| relative_file(&f, &book.root)).transpose()?;
            let entries: Vec<&Entry> = book
                .entries
                .iter()
                .filter(|e| statuses.is_empty() || statuses.contains(&e.status))
                .filter(|e| audience.is_none_or(|a| e.audience == a))
                .filter(|e| kind.is_none_or(|k| e.kind == k))
                .filter(|e| task.is_none() || e.task == task)
                .filter(|e| file.as_ref().is_none_or(|f| e.file == *f))
                .collect();
            let human = if entries.is_empty() {
                "no entries".to_owned()
            } else {
                render::entry_table(&entries)
            };
            Ok(Output::new(to_json(&entries), human))
        }
        CopyCommand::Show { id } => {
            let book = store.read(name)?;
            let entry = book.entry(&id)?;
            Ok(Output::new(to_json(entry), render::entry_detail(entry)))
        }
        CopyCommand::Propose {
            id,
            text,
            by,
            note,
            force,
        } => {
            let text = non_empty("proposal", text)?;
            let entry = update_entry(store, name, &id, |entry| {
                if entry.status == Status::Applied {
                    bail!(
                        "{id} is applied: its text is in the code now; add a new entry to change it again"
                    );
                }
                if let Some(d) = placeholder::diff(&entry.text, &text)
                    && !force
                {
                    bail!(
                        "the proposal's placeholders differ from the current text's: {d}. Keep the same placeholders, or pass --force to propose it anyway"
                    );
                }
                let n = entry.proposals.last().map_or(1, |p| p.n + 1);
                entry.proposals.push(Proposal {
                    n,
                    at: now(),
                    by,
                    text,
                    note,
                });
                entry.status = Status::Proposed;
                clear_decision(entry);
                Ok(())
            })?;
            let n = entry.proposals.last().map_or(0, |p| p.n);
            Ok(Output::new(
                to_json(&entry),
                format!("proposal {n} on {id}"),
            ))
        }
        CopyCommand::Approve {
            id,
            by,
            proposal,
            force,
        } => {
            let entry = update_entry(store, name, &id, |entry| {
                if entry.status == Status::Applied {
                    bail!("{id} is applied: add a new entry to change it again");
                }
                let Some(latest) = entry.proposals.last() else {
                    bail!("{id} has no proposals: propose wording first, or keep the current text");
                };
                let n = proposal.unwrap_or(latest.n);
                let Some(chosen) = entry.proposal(n) else {
                    bail!("{id} has no proposal {n}: it has 1 to {}", latest.n);
                };
                if let Some(d) = placeholder::diff(&entry.text, &chosen.text)
                    && !force
                {
                    bail!(
                        "proposal {n}'s placeholders differ from the current text's: {d}. Propose again with the same placeholders, or pass --force to approve it anyway"
                    );
                }
                entry.status = Status::Approved;
                clear_decision(entry);
                entry.approved = Some(n);
                entry.approved_by = Some(by);
                Ok(())
            })?;
            let n = entry.approved.unwrap_or_default();
            Ok(Output::new(
                to_json(&entry),
                format!("approved proposal {n} on {id}"),
            ))
        }
        CopyCommand::Keep { id, by } => {
            let entry = update_entry(store, name, &id, |entry| {
                if entry.status == Status::Applied {
                    bail!("{id} is applied: add a new entry to change it again");
                }
                entry.status = Status::Kept;
                clear_decision(entry);
                entry.kept_by = Some(by);
                Ok(())
            })?;
            Ok(Output::new(
                to_json(&entry),
                format!("{id} keeps its current text"),
            ))
        }
        CopyCommand::Reopen { id } => {
            let entry = update_entry(store, name, &id, |entry| {
                if !matches!(entry.status, Status::Approved | Status::Kept) {
                    bail!(
                        "{id} is {}: only an approved or kept entry can be reopened",
                        entry.status
                    );
                }
                entry.status = if entry.proposals.is_empty() {
                    Status::Draft
                } else {
                    Status::Proposed
                };
                clear_decision(entry);
                Ok(())
            })?;
            let human = format!("reopened {id}: {}", entry.status);
            Ok(Output::new(to_json(&entry), human))
        }
        CopyCommand::Note { id, text, by } => {
            let entry = update_entry(store, name, &id, |entry| {
                entry.notes.push(Note {
                    at: now(),
                    by,
                    text,
                });
                Ok(())
            })?;
            Ok(Output::new(to_json(&entry), format!("noted on {id}")))
        }
        CopyCommand::Check { ids, root } => {
            let book = store.read(name)?;
            let files = root::files_root(&book.root, root)?;
            let root = &files.path;
            let entries: Vec<&Entry> = if ids.is_empty() {
                book.entries
                    .iter()
                    .filter(|e| e.status != Status::Applied)
                    .collect()
            } else {
                ids.iter().map(|id| book.entry(id)).collect::<Result<_>>()?
            };
            let checked: Vec<(&Entry, check::Check)> = entries
                .into_iter()
                .map(|e| (e, check::check(root, &e.file, &e.text)))
                .collect();
            let shown_root = files.shown();
            let json: Vec<Value> = checked
                .iter()
                .map(|(e, c)| {
                    json!({ "id": e.id, "file": e.file, "text": e.text, "root": root.display().to_string(), "root_note": files.note, "check": to_json(c) })
                })
                .collect();
            let human = if checked.is_empty() {
                "no entries to check".to_owned()
            } else {
                format!("root {shown_root}\n{}", render::check_table(&checked))
            };
            Ok(Output::new(json!(json), human))
        }
        CopyCommand::Pending { root } => {
            let book = store.read(name)?;
            let files = root::files_root(&book.root, root)?;
            let root = &files.path;
            let shown_root = files.shown();
            let mut json = Vec::new();
            let mut items = Vec::new();
            for entry in book.entries.iter().filter(|e| e.status == Status::Approved) {
                let new_text = approved_text(entry)?;
                let check = check::check(root, &entry.file, &entry.text);
                let new_check = check::check(root, &entry.file, new_text);
                json.push(json!({
                    "id": entry.id,
                    "file": entry.file,
                    "root": root.display().to_string(),
                    "root_note": files.note,
                    "kind": entry.kind,
                    "audience": entry.audience,
                    "task": entry.task,
                    "text": entry.text,
                    "new_text": new_text,
                    "check": to_json(&check),
                    "new_check": to_json(&new_check),
                }));
                items.push(render::PendingItem {
                    entry,
                    new_text,
                    check,
                    new_check,
                });
            }
            let human = if items.is_empty() {
                "no approved entries".to_owned()
            } else {
                format!("root {shown_root}\n\n{}", render::pending(&items))
            };
            Ok(Output::new(json!(json), human))
        }
        CopyCommand::Applied {
            id,
            sha,
            force,
            root,
        } => {
            let files = root::files_root(&store.read(name)?.root, root)?;
            let root = &files.path;
            let shown_root = files.shown();
            let entry = store.update(name, |book| {
                let entry = book.entry_mut(&id)?;
                if entry.status != Status::Approved {
                    bail!(
                        "{id} is {}, not approved: only an approved entry can be applied",
                        entry.status
                    );
                }
                let new_text = approved_text(entry)?.to_owned();
                let problems = check::applied_problems(root, &entry.file, &entry.text, &new_text);
                if !problems.is_empty() && !force {
                    bail!(
                        "cannot mark {id} applied from root {shown_root}: {}. Change the code first, point --file at the right file with `tg copy set {id} --file`, run it from the worktree that holds the change or pass --root, or pass --force",
                        problems.join("; ")
                    );
                }
                entry.text = new_text;
                entry.status = Status::Applied;
                entry.applied_sha = Some(sha);
                entry.applied_at = Some(now());
                entry.touch();
                Ok(entry.clone())
            })?;
            let mut json = to_json(&entry);
            json["root"] = json!(root.display().to_string());
            json["root_note"] = json!(files.note);
            Ok(Output::new(
                json,
                format!(
                    "{id} applied in {} (root {shown_root})",
                    entry.applied_sha.as_deref().unwrap_or("")
                ),
            ))
        }
        CopyCommand::Rm { id } => {
            let entry = store.update(name, |book| {
                book.entry(&id)?;
                let index = book
                    .entries
                    .iter()
                    .position(|e| e.id == id)
                    .expect("checked above");
                Ok(book.entries.remove(index))
            })?;
            Ok(Output::new(
                json!({ "removed": to_json(&entry) }),
                format!("removed {id}"),
            ))
        }
    }
}

/// Runs `change` on one entry, marks it updated and saves the book; returns the entry as saved.
fn update_entry(
    store: &BookStore,
    name: &str,
    id: &str,
    change: impl FnOnce(&mut Entry) -> Result<()>,
) -> Result<Entry> {
    store.update(name, |book| {
        let entry = book.entry_mut(id)?;
        change(entry)?;
        entry.touch();
        Ok(entry.clone())
    })
}

/// The approved proposal's text; an approved entry whose proposal is gone was edited by hand.
fn approved_text(entry: &Entry) -> Result<&str> {
    entry.approved_text().ok_or_else(|| match entry.approved {
        Some(n) => anyhow!(
            "{} is approved, but it has no proposal {n}: fix the book file, or reopen {} and approve again",
            entry.id,
            entry.id
        ),
        None => anyhow!(
            "{} is approved, but names no approved proposal: fix the book file, or reopen {} and approve again",
            entry.id,
            entry.id
        ),
    })
}

/// Forgets an approval or a decision to keep, for an entry whose status is changing.
fn clear_decision(entry: &mut Entry) {
    entry.approved = None;
    entry.approved_by = None;
    entry.kept_by = None;
}

fn apply_changes(entry: &mut Entry, changes: EntryChanges, root: &str) -> Result<()> {
    let EntryChanges {
        text,
        file,
        kind,
        audience,
        task,
        clear,
        force,
    } = changes;
    if task.is_some() && clear.contains(&EntryField::Task) {
        bail!("--task and --clear task both given: pick one");
    }
    let sets_nothing = text.is_none()
        && file.is_none()
        && kind.is_none()
        && audience.is_none()
        && task.is_none()
        && clear.is_empty();
    if sets_nothing {
        bail!("nothing to change: pass a field such as --text, or --clear task");
    }
    if let Some(text) = text {
        let text = non_empty("text", text)?;
        if let Some(n) = entry.approved.filter(|_| entry.status == Status::Approved)
            && let Some(approved) = entry.approved_text()
            && let Some(d) = placeholder::diff(&text, approved)
            && !force
        {
            bail!(
                "approved proposal {n}'s placeholders differ from the new text's: {d}. Reopen {} and propose again, or pass --force to keep the approval",
                entry.id
            );
        }
        entry.text = text;
    }
    if let Some(file) = file {
        entry.file = relative_file(&file, root)?;
    }
    if let Some(kind) = kind {
        entry.kind = kind;
    }
    if let Some(audience) = audience {
        entry.audience = audience;
    }
    if let Some(task) = validate_task(task)? {
        entry.task = Some(task);
    }
    for field in clear {
        match field {
            EntryField::Task => entry.task = None,
        }
    }
    entry.touch();
    Ok(())
}
