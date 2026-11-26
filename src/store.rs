use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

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
        if let Some(home) = std::env::var_os("TG_HOME").filter(|v| !v.is_empty()) {
            return Ok(Store::new(home));
        }
        let Some(user_home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
            bail!("cannot find the graph directory: set TG_HOME or HOME");
        };
        Ok(Store::new(
            PathBuf::from(user_home).join(".claude").join("taskgraph"),
        ))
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

    pub fn create(&self, graph: &Graph) -> Result<()> {
        validate_name("graph name", &graph.name)?;
        let _lock = self.lock(&graph.name, LockMode::Exclusive)?;
        let path = self.graph_path(&graph.name);
        if path.exists() {
            bail!("graph {} already exists at {}", graph.name, path.display());
        }
        self.write(graph)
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
        self.write(&graph)?;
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
        let graph: Graph = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a valid graph file", path.display()))?;
        if graph.version != FORMAT_VERSION {
            bail!(
                "{} has format version {}, and this tg reads version {FORMAT_VERSION}",
                path.display(),
                graph.version
            );
        }
        Ok(graph)
    }

    /// Writes to a temp file in the same directory, fsyncs it, then renames it over the graph,
    /// so a reader never sees a half-written file.
    fn write(&self, graph: &Graph) -> Result<()> {
        let path = self.graph_path(&graph.name);
        let tmp = self
            .dir
            .join(format!(".{}.json.{}.tmp", graph.name, std::process::id()));
        let bytes = to_bytes(graph)?;
        let result = (|| -> Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, &path)?;
            File::open(&self.dir)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.with_context(|| format!("cannot write {}", path.display()))
    }
}

/// The exact bytes a graph is stored as: pretty JSON, struct field order, tasks sorted by ID.
pub fn to_bytes(graph: &Graph) -> Result<Vec<u8>> {
    let mut graph = graph.clone();
    graph.normalise();
    let mut bytes = serde_json::to_vec_pretty(&graph)?;
    bytes.push(b'\n');
    Ok(bytes)
}
