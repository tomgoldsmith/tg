use std::fs;
use std::time::SystemTime;

use anyhow::Result;

use crate::model::Graph;
use crate::store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

/// A graph file watched by modification time and size.
pub struct Source<'s> {
    store: &'s Store,
    name: String,
    seen: Option<Stamp>,
}

impl<'s> Source<'s> {
    pub fn open(store: &'s Store, name: &str) -> Result<(Self, Graph)> {
        let mut source = Source {
            store,
            name: name.to_owned(),
            seen: None,
        };
        let seen = source.stamp();
        let graph = store.read(name)?;
        source.seen = seen;
        Ok((source, graph))
    }

    fn stamp(&self) -> Option<Stamp> {
        let meta = fs::metadata(self.store.graph_path(&self.name)).ok()?;
        Some(Stamp {
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }

    /// The graph again when the file changed since the last good read, `None` when it did not.
    /// A failed read leaves the last good stamp in place, so the next poll tries again.
    pub fn poll(&mut self) -> Option<Result<Graph>> {
        let now = self.stamp();
        if now.is_some() && now == self.seen {
            return None;
        }
        Some(self.store.read(&self.name).inspect(|_| self.seen = now))
    }
}
