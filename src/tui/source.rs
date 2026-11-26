use std::fs;
use std::time::SystemTime;

use anyhow::Result;

use crate::store::{DocStore, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

/// A graph or book file watched by modification time and size.
pub struct Source<'s, D> {
    store: &'s DocStore<D>,
    name: String,
    seen: Option<Stamp>,
}

impl<'s, D: Document> Source<'s, D> {
    pub fn open(store: &'s DocStore<D>, name: &str) -> Result<(Self, D)> {
        let mut source = Source {
            store,
            name: name.to_owned(),
            seen: None,
        };
        let seen = source.stamp();
        let doc = store.read(name)?;
        source.seen = seen;
        Ok((source, doc))
    }

    fn stamp(&self) -> Option<Stamp> {
        let meta = fs::metadata(self.store.path(&self.name)).ok()?;
        Some(Stamp {
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }

    /// The document again when the file changed since the last good read, `None` when it did
    /// not. A failed read leaves the last good stamp in place, so the next poll tries again.
    pub fn poll(&mut self) -> Option<Result<D>> {
        let now = self.stamp();
        if now.is_some() && now == self.seen {
            return None;
        }
        Some(self.store.read(&self.name).inspect(|_| self.seen = now))
    }
}
