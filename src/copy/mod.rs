pub mod model;
mod render;

use anyhow::{Context, Result, bail};
use serde_json::json;

use crate::cli::{CopyCommand, EntryChanges, EntryField};
use crate::model::{Note, validate_name};
use crate::store::DocStore;
use crate::{Output, to_json};
use model::{Book, Entry, NewEntry, relative_file};

/// The copybooks in `$TG_HOME`, one `<book>.copy.json` each.
pub type BookStore = DocStore<Book>;

fn selected_book(book: Option<String>) -> Result<String> {
    let Some(name) = book.filter(|b| !b.is_empty()) else {
        bail!("no book selected: pass --book <name> or set TG_BOOK");
    };
    validate_name("book name", &name)?;
    Ok(name)
}

/// The root as stored: absolute, joined to the current directory with symlinks left as given.
fn absolute_root(root: Option<String>) -> Result<String> {
    let given = root.unwrap_or_else(|| ".".to_owned());
    let absolute = std::path::absolute(&given)
        .with_context(|| format!("cannot make the root path {given} absolute"))?;
    if !absolute.is_dir() {
        bail!("the root {} is not a directory", absolute.display());
    }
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
    }
}

fn apply_changes(entry: &mut Entry, changes: EntryChanges, root: &str) -> Result<()> {
    let EntryChanges {
        text,
        file,
        kind,
        audience,
        task,
        clear,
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
        entry.text = non_empty("text", text)?;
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
