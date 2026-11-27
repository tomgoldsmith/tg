use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::model::{FORMAT_VERSION, Graph, validate_name, validate_prefix};

/// A kind of file kept in `$TG_HOME`: one `<name><SUFFIX>.json` per document, with a
/// `<name><SUFFIX>.lock` beside it.
pub trait Document: Serialize + DeserializeOwned {
    /// What the document is called in messages, such as "graph".
    const KIND: &'static str;
    /// Goes between the name and `.json`. Names cannot contain a dot, so documents whose
    /// suffixes differ never share a file.
    const SUFFIX: &'static str;
    /// The command that creates one, named when a document is missing.
    const INIT: &'static str;
    /// The newest format version this tg reads; it reads every version from 1 up to it.
    const MAX_VERSION: u32 = FORMAT_VERSION;

    fn name(&self) -> &str;

    /// Puts the document in its stored order, so the file diffs cleanly.
    fn normalise(&mut self);
}

/// The directory of documents of one kind.
pub struct DocStore<D> {
    dir: PathBuf,
    doc: PhantomData<fn() -> D>,
}

/// The graphs in `$TG_HOME`.
pub type Store = DocStore<Graph>;

enum LockMode {
    Shared,
    Exclusive,
}

impl<D: Document> DocStore<D> {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        DocStore {
            dir: dir.into(),
            doc: PhantomData,
        }
    }

    /// `$TG_HOME`, or `~/.claude/taskgraph` when it is unset or empty.
    pub fn from_env() -> Result<Self> {
        let dir = graph_dir(std::env::var_os("TG_HOME"), std::env::var_os("HOME"))?;
        Ok(DocStore::new(dir))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}{}.json", D::SUFFIX))
    }

    fn validate(name: &str) -> Result<()> {
        validate_name(&format!("{} name", D::KIND), name)
    }

    fn lock(&self, name: &str, mode: LockMode) -> Result<File> {
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let path = self.dir.join(format!("{name}{}.lock", D::SUFFIX));
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("cannot open lock file {}", path.display()))?;
        match mode {
            LockMode::Shared => file.lock_shared(),
            LockMode::Exclusive => file.lock(),
        }
        .with_context(|| format!("cannot lock {}", path.display()))?;
        Ok(file)
    }

    /// Names of the documents of this kind in the directory, sorted. An absent directory has none.
    pub fn list(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).context(format!("cannot read {}", self.dir.display())),
        };
        let mut names = Vec::new();
        for entry in entries {
            let file_name = entry?.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            if let Some(name) = file_name
                .strip_suffix(".json")
                .and_then(|stem| stem.strip_suffix(D::SUFFIX))
                && Self::validate(name).is_ok()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Saves `doc` as a new document under its own name; fails if one by that name exists.
    pub fn create_new(&self, mut doc: D) -> Result<D> {
        let name = doc.name().to_owned();
        Self::validate(&name)?;
        let _lock = self.lock(&name, LockMode::Exclusive)?;
        let path = self.path(&name);
        if path.exists() {
            bail!("{} {name} already exists at {}", D::KIND, path.display());
        }
        self.write(&name, &mut doc)?;
        Ok(doc)
    }

    pub fn read(&self, name: &str) -> Result<D> {
        Self::validate(name)?;
        self.ensure_exists(name)?;
        let _lock = self.lock(name, LockMode::Shared)?;
        self.load(name)
    }

    /// Runs `change` on the document under an exclusive lock and saves the result.
    /// Nothing is written when `change` returns an error.
    pub fn update<T>(&self, name: &str, change: impl FnOnce(&mut D) -> Result<T>) -> Result<T> {
        Self::validate(name)?;
        self.ensure_exists(name)?;
        let _lock = self.lock(name, LockMode::Exclusive)?;
        let mut doc = self.load(name)?;
        let out = change(&mut doc)?;
        self.write(name, &mut doc)?;
        Ok(out)
    }

    fn ensure_exists(&self, name: &str) -> Result<()> {
        if !self.path(name).exists() {
            bail!(
                "no {} {name} in {}: run `{} {name}`",
                D::KIND,
                self.dir.display(),
                D::INIT
            );
        }
        Ok(())
    }

    fn load(&self, name: &str) -> Result<D> {
        let path = self.path(name);
        let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let not_valid = || format!("{} is not a valid {} file", path.display(), D::KIND);
        let Versioned { version } = serde_json::from_slice(&bytes).with_context(not_valid)?;
        let max = D::MAX_VERSION;
        if version > max {
            bail!(
                "{} has format version {version}, written by a newer tg; this tg reads version {max}: upgrade tg",
                path.display()
            );
        }
        if version < FORMAT_VERSION {
            bail!(
                "{} has format version {version}, and this tg reads version {max}",
                path.display()
            );
        }
        let doc: D = serde_json::from_slice(&bytes).with_context(not_valid)?;
        if doc.name() != name {
            bail!(
                "{} holds {} {:?}, not {name:?}: was it copied or renamed? Set its \"name\" to {name:?}, or rename the file back",
                path.display(),
                D::KIND,
                doc.name()
            );
        }
        Ok(doc)
    }

    /// Writes to a temp file in the same directory, fsyncs it, then renames it over the document,
    /// so a reader never sees a half-written file. Callers hold the exclusive lock, which is
    /// what makes one fixed temp name safe; it also replaces a temp file a crash left behind.
    fn write(&self, name: &str, doc: &mut D) -> Result<()> {
        let path = self.path(name);
        let tmp = path.with_file_name(format!(".{name}{}.json.tmp", D::SUFFIX));
        let bytes = to_bytes(doc)?;
        let result = (|| -> Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, &path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.with_context(|| format!("cannot write {}", path.display()))?;
        // The rename has landed, so the change is saved; a failed directory sync only weakens
        // its durability across a power loss, which is not worth failing the command over.
        if let Err(e) = File::open(&self.dir).and_then(|dir| dir.sync_all()) {
            eprintln!(
                "tg: warning: saved {}, but cannot sync {}: {e}",
                path.display(),
                self.dir.display()
            );
        }
        Ok(())
    }
}

impl DocStore<Graph> {
    pub fn graph_path(&self, name: &str) -> PathBuf {
        self.path(name)
    }

    /// Creates and saves an empty graph called `name`; fails if it exists.
    pub fn create(&self, name: &str) -> Result<Graph> {
        self.create_with_prefix(name, None)
    }

    /// Creates and saves an empty graph called `name` whose tasks are numbered `<prefix>-NN`
    /// when a prefix is given; fails if it exists.
    pub fn create_with_prefix(&self, name: &str, prefix: Option<&str>) -> Result<Graph> {
        Self::validate(name)?;
        let mut graph = Graph::new(name);
        if let Some(prefix) = prefix {
            validate_prefix(prefix)?;
            graph.set_prefix(prefix)?;
        }
        self.create_new(graph)
    }
}

/// Read before the full document, so a file from a newer tg is refused for its version rather
/// than for the fields this tg does not know.
#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

/// The graph directory from the values of `TG_HOME` and `HOME`: `TG_HOME` with a leading `~/`
/// expanded, or `$HOME/.claude/taskgraph` when `TG_HOME` is unset or empty.
fn graph_dir(tg_home: Option<OsString>, home: Option<OsString>) -> Result<PathBuf> {
    let home = home.filter(|v| !v.is_empty()).map(PathBuf::from);
    let Some(tg_home) = tg_home.filter(|v| !v.is_empty()).map(PathBuf::from) else {
        let Some(home) = home else {
            bail!("cannot find the graph directory: set TG_HOME or HOME");
        };
        return Ok(home.join(".claude").join("taskgraph"));
    };
    let dir = match tg_home.strip_prefix("~") {
        Ok(rest) => {
            let Some(home) = home else {
                bail!(
                    "TG_HOME is {} but HOME is not set to expand ~",
                    tg_home.display()
                );
            };
            home.join(rest)
        }
        Err(_) => tg_home,
    };
    if !dir.is_absolute() {
        bail!(
            "TG_HOME must be an absolute path or start with ~/, not {}",
            dir.display()
        );
    }
    Ok(dir)
}

/// The exact bytes a document is stored as: pretty JSON in struct field order, after
/// normalising `doc` in place.
pub fn to_bytes<D: Document>(doc: &mut D) -> Result<Vec<u8>> {
    doc.normalise();
    let mut bytes = serde_json::to_vec_pretty(doc)?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tg_home: Option<&str>, home: Option<&str>) -> Result<PathBuf> {
        graph_dir(tg_home.map(OsString::from), home.map(OsString::from))
    }

    #[test]
    fn tg_home_defaults_under_home() {
        assert_eq!(
            dir(None, Some("/u")).unwrap(),
            PathBuf::from("/u/.claude/taskgraph")
        );
        assert_eq!(
            dir(Some(""), Some("/u")).unwrap(),
            PathBuf::from("/u/.claude/taskgraph")
        );
    }

    #[test]
    fn tg_home_expands_a_leading_tilde_from_home() {
        assert_eq!(
            dir(Some("~/graphs"), Some("/u")).unwrap(),
            PathBuf::from("/u/graphs")
        );
        let err = dir(Some("~/graphs"), None).unwrap_err().to_string();
        assert!(err.contains("HOME is not set"), "{err}");
    }

    #[test]
    fn tg_home_must_be_absolute() {
        for relative in ["graphs", "./graphs", "~other/graphs"] {
            let err = dir(Some(relative), Some("/u")).unwrap_err().to_string();
            assert!(err.contains("TG_HOME must be an absolute path"), "{err}");
        }
        assert_eq!(dir(Some("/g"), None).unwrap(), PathBuf::from("/g"));
    }
}
