use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// The directory entries' files are read from, and why it is not the one the caller expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesRoot {
    pub path: PathBuf,
    /// Set when the current directory is a worktree of the book's repo that lacks the book
    /// root's directory, so the book's root is read instead.
    pub note: Option<String>,
}

impl FilesRoot {
    /// The path, with the note in brackets after it.
    pub fn shown(&self) -> String {
        match &self.note {
            Some(note) => format!("{} ({note})", self.path.display()),
            None => self.path.display().to_string(),
        }
    }
}

/// Where `book_root` is in the worktree holding the current directory.
enum InWorktree {
    At(PathBuf),
    /// The worktree has no directory at the book root's path below its top level.
    Lacks(PathBuf),
}

/// The directory `check`, `pending` and `applied` read entries' files from. `given` (from
/// `--root` or `TG_COPY_ROOT`) wins. Otherwise, when the current directory is in a worktree of
/// the same repo as `book_root`, the same place in that worktree, so an engineer applying copy
/// in their own worktree checks their own files. Otherwise `book_root`.
pub fn files_root(book_root: &str, given: Option<String>) -> Result<FilesRoot> {
    let cwd = std::env::current_dir().ok();
    files_root_from(book_root, given, cwd.as_deref())
}

/// [`files_root`] as seen from `cwd`, the directory a worktree is looked for in.
pub fn files_root_from(
    book_root: &str,
    given: Option<String>,
    cwd: Option<&Path>,
) -> Result<FilesRoot> {
    if let Some(given) = given.filter(|g| !g.is_empty()) {
        let absolute = std::path::absolute(&given)
            .with_context(|| format!("cannot make the root path {given} absolute"))?;
        if !absolute.is_dir() {
            bail!("the root {} is not a directory", absolute.display());
        }
        return Ok(FilesRoot {
            path: absolute,
            note: None,
        });
    }
    let book_root = PathBuf::from(book_root);
    let in_worktree = cwd.and_then(|cwd| same_place_in_worktree(&book_root, cwd));
    Ok(match in_worktree {
        Some(InWorktree::At(root)) if !same_dir(&root, &book_root) => FilesRoot {
            path: root,
            note: None,
        },
        Some(InWorktree::Lacks(relative)) => FilesRoot {
            path: book_root,
            note: Some(format!("this worktree has no {}", relative.display())),
        },
        _ => FilesRoot {
            path: book_root,
            note: None,
        },
    })
}

/// Where `book_root` sits inside the worktree that holds `cwd`, when both belong to one repo.
fn same_place_in_worktree(book_root: &Path, cwd: &Path) -> Option<InWorktree> {
    let (book_common, book_top) = git_dirs(book_root)?;
    let (cwd_common, cwd_top) = git_dirs(cwd)?;
    if book_common != cwd_common {
        return None;
    }
    let inside = book_root.canonicalize().ok()?;
    let relative = inside.strip_prefix(&book_top).ok()?;
    let root = if relative.as_os_str().is_empty() {
        cwd_top
    } else {
        cwd_top.join(relative)
    };
    Some(if root.is_dir() {
        InWorktree::At(root)
    } else {
        InWorktree::Lacks(relative.to_path_buf())
    })
}

/// The canonical git common directory and top level of the worktree holding `dir`.
fn git_dirs(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--git-common-dir", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8(out.stdout).ok()?;
    let mut lines = stdout.lines();
    let common = dir.join(lines.next()?).canonicalize().ok()?;
    let top = PathBuf::from(lines.next()?).canonicalize().ok()?;
    Some((common, top))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
