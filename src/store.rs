use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::model::{FORMAT_VERSION, Graph, validate_name};

/// The directory of graph files, one `<graph>.json` per graph with a `<graph>.lock` beside it.
pub struct Store {
    dir: PathBuf,
}

enum LockMode {
    Shared,
    Exclusive,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Store { dir: dir.into() }
    }

    /// `$TG_HOME`, or `~/.claude/taskgraph` when it is unset or empty.
    pub fn from_env() -> Result<Self> {
        let dir = graph_dir(std::env::var_os("TG_HOME"), std::env::var_os("HOME"))?;
        Ok(Store::new(dir))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn graph_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }

    fn lock(&self, name: &str, mode: LockMode) -> Result<File> {
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let path = self.dir.join(format!("{name}.lock"));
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

    /// Names of the graphs in the directory, sorted. An absent directory has none.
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
            if let Some(name) = file_name.strip_suffix(".json")
                && validate_name("graph name", name).is_ok()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Creates and saves an empty graph called `name`; fails if it exists.
    pub fn create(&self, name: &str) -> Result<Graph> {
        validate_name("graph name", name)?;
        let _lock = self.lock(name, LockMode::Exclusive)?;
        let path = self.graph_path(name);
        if path.exists() {
            bail!("graph {name} already exists at {}", path.display());
        }
        let mut graph = Graph::new(name);
        self.write(name, &mut graph)?;
        Ok(graph)
    }

    pub fn read(&self, name: &str) -> Result<Graph> {
        validate_name("graph name", name)?;
        self.ensure_exists(name)?;
        let _lock = self.lock(name, LockMode::Shared)?;
        self.load(name)
    }

    /// Runs `change` on the graph under an exclusive lock and saves the result.
    /// Nothing is written when `change` returns an error.
    pub fn update<T>(&self, name: &str, change: impl FnOnce(&mut Graph) -> Result<T>) -> Result<T> {
        validate_name("graph name", name)?;
        self.ensure_exists(name)?;
        let _lock = self.lock(name, LockMode::Exclusive)?;
        let mut graph = self.load(name)?;
        let out = change(&mut graph)?;
        self.write(name, &mut graph)?;
        Ok(out)
    }

    fn ensure_exists(&self, name: &str) -> Result<()> {
        if !self.graph_path(name).exists() {
            bail!(
                "no graph {name} in {}: run `tg init {name}`",
                self.dir.display()
            );
        }
        Ok(())
    }

    fn load(&self, name: &str) -> Result<Graph> {
        let path = self.graph_path(name);
        let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let not_a_graph = || format!("{} is not a valid graph file", path.display());
        let Versioned { version } = serde_json::from_slice(&bytes).with_context(not_a_graph)?;
        if version > FORMAT_VERSION {
            bail!(
                "{} has format version {version}, written by a newer tg; this tg reads version {FORMAT_VERSION}: upgrade tg",
                path.display()
            );
        }
        if version != FORMAT_VERSION {
            bail!(
                "{} has format version {version}, and this tg reads version {FORMAT_VERSION}",
                path.display()
            );
        }
        let graph: Graph = serde_json::from_slice(&bytes).with_context(not_a_graph)?;
        if graph.name != name {
            bail!(
                "{} holds graph {:?}, not {name:?}: was it copied or renamed? Set its \"name\" to {name:?}, or rename the file back",
                path.display(),
                graph.name
            );
        }
        Ok(graph)
    }

    /// Writes to a temp file in the same directory, fsyncs it, then renames it over the graph,
    /// so a reader never sees a half-written file. Callers hold the exclusive lock, which is
    /// what makes one fixed temp name safe; it also replaces a temp file a crash left behind.
    fn write(&self, name: &str, graph: &mut Graph) -> Result<()> {
        let path = self.graph_path(name);
        let tmp = path.with_file_name(format!(".{name}.json.tmp"));
        let bytes = to_bytes(graph)?;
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

/// Read before the full graph, so a file from a newer tg is refused for its version rather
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

/// The exact bytes a graph is stored as: pretty JSON, struct field order, tasks sorted by ID.
/// Normalises `graph` in place to get there.
pub fn to_bytes(graph: &mut Graph) -> Result<Vec<u8>> {
    graph.normalise();
    let mut bytes = serde_json::to_vec_pretty(graph)?;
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
