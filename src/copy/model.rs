use std::fmt;
use std::path::{Component, Path};

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::model::{FORMAT_VERSION, Note, now};
use crate::store::Document;

/// A project's copybook: the user-facing strings in one repo and the wording proposed for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub version: u32,
    pub name: String,
    /// The absolute path of the repo every entry's `file` is relative to.
    pub root: String,
    pub created_at: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    /// The wording in the code now.
    pub text: String,
    pub file: String,
    pub kind: Kind,
    pub audience: Audience,
    pub task: Option<String>,
    pub status: Status,
    pub proposals: Vec<Proposal>,
    pub approved: Option<u32>,
    pub approved_by: Option<String>,
    pub kept_by: Option<String>,
    pub applied_sha: Option<String>,
    pub applied_at: Option<String>,
    pub notes: Vec<Note>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub n: u32,
    pub at: String,
    pub by: String,
    pub text: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Button,
    Label,
    Heading,
    Body,
    Error,
    Toast,
    Empty,
    Notification,
    Email,
    Tooltip,
    Other,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Button => "button",
            Kind::Label => "label",
            Kind::Heading => "heading",
            Kind::Body => "body",
            Kind::Error => "error",
            Kind::Toast => "toast",
            Kind::Empty => "empty",
            Kind::Notification => "notification",
            Kind::Email => "email",
            Kind::Tooltip => "tooltip",
            Kind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Customer,
    Staff,
}

impl Audience {
    pub fn as_str(self) -> &'static str {
        match self {
            Audience::Customer => "customer",
            Audience::Staff => "staff",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Proposed,
    Approved,
    Kept,
    Applied,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Proposed => "proposed",
            Status::Approved => "approved",
            Status::Kept => "kept",
            Status::Applied => "applied",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Book {
    pub fn new(name: &str, root: &str) -> Self {
        Book {
            version: FORMAT_VERSION,
            name: name.to_owned(),
            root: root.to_owned(),
            created_at: now(),
            entries: Vec::new(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn entry(&self, id: &str) -> Result<&Entry> {
        match self.find(id) {
            Some(entry) => Ok(entry),
            None => bail!("no entry {id} in book {}", self.name),
        }
    }

    pub fn entry_mut(&mut self, id: &str) -> Result<&mut Entry> {
        let name = &self.name;
        self.entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| anyhow!("no entry {id} in book {name}"))
    }
}

impl Document for Book {
    const KIND: &'static str = "book";
    const SUFFIX: &'static str = ".copy";
    const INIT: &'static str = "tg copy init";

    fn name(&self) -> &str {
        &self.name
    }

    /// Puts entries in ID order.
    fn normalise(&mut self) {
        self.entries.sort_by(|a, b| a.id.cmp(&b.id));
    }
}

/// What `tg copy add` captures about a string.
pub struct NewEntry {
    pub id: String,
    pub text: String,
    pub file: String,
    pub kind: Kind,
    pub audience: Audience,
}

impl Entry {
    pub fn new(new: NewEntry) -> Self {
        let at = now();
        let NewEntry {
            id,
            text,
            file,
            kind,
            audience,
        } = new;
        Entry {
            id,
            text,
            file,
            kind,
            audience,
            task: None,
            status: Status::Draft,
            proposals: Vec::new(),
            approved: None,
            approved_by: None,
            kept_by: None,
            applied_sha: None,
            applied_at: None,
            notes: Vec::new(),
            created_at: at.clone(),
            updated_at: at,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = now();
    }

    pub fn proposal(&self, n: u32) -> Option<&Proposal> {
        self.proposals.iter().find(|p| p.n == n)
    }

    /// The text of the approved proposal while the entry is approved.
    pub fn approved_text(&self) -> Option<&str> {
        if self.status != Status::Approved {
            return None;
        }
        Some(&self.proposal(self.approved?)?.text)
    }

    /// The wording waiting to replace `text`: the approved proposal, or the latest one while
    /// the entry is proposed.
    pub fn new_text(&self) -> Option<&str> {
        match self.status {
            Status::Approved => self.approved_text(),
            Status::Proposed => self.proposals.last().map(|p| p.text.as_str()),
            Status::Draft | Status::Kept | Status::Applied => None,
        }
    }
}

/// `file` as stored: relative to the book's root, with `.` and `..` resolved and `/` between
/// parts. Refuses a path that is absolute or leads outside the root.
pub fn relative_file(file: &str, root: &str) -> Result<String> {
    let mut parts: Vec<&str> = Vec::new();
    for component in Path::new(file).components() {
        match component {
            Component::Normal(part) => match part.to_str() {
                Some(part) => parts.push(part),
                None => bail!("the file path {file:?} is not UTF-8"),
            },
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.pop().is_none() {
                    bail!(
                        "the file {file} is outside the book's root {root}: give a path inside it"
                    );
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                bail!("the file {file} is absolute: give a path relative to the book's root {root}")
            }
        }
    }
    if parts.is_empty() {
        bail!("the file {file:?} names no file: give a path relative to the book's root {root}");
    }
    Ok(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_file_is_kept_with_dots_resolved() {
        assert_eq!(relative_file("src/a.ts", "/r").unwrap(), "src/a.ts");
        assert_eq!(relative_file("./src/x/../a.ts", "/r").unwrap(), "src/a.ts");
    }

    #[test]
    fn a_file_outside_the_root_is_refused() {
        for (bad, says) in [
            ("/etc/passwd", "is absolute"),
            ("../other/a.ts", "outside the book's root"),
            ("src/../../a.ts", "outside the book's root"),
            ("", "names no file"),
            ("src/..", "names no file"),
        ] {
            let err = relative_file(bad, "/r").unwrap_err().to_string();
            assert!(err.contains(says), "{bad:?}: {err}");
        }
    }
}
