use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// The directory `check`, `pending` and `applied` read entries' files from. `given` (from
/// `--root` or `TG_COPY_ROOT`) wins. Otherwise, when the current directory is in a worktree of
/// the same repo as `book_root`, the same place in that worktree, so an engineer applying copy
/// in their own worktree checks their own files. Otherwise `book_root`.
pub fn files_root(book_root: &str, given: Option<String>) -> Result<PathBuf> {
    let cwd = std::env::current_dir().ok();
    files_root_from(book_root, given, cwd.as_deref())
}

/// [`files_root`] as seen from `cwd`, the directory a worktree is looked for in.
pub fn files_root_from(
    book_root: &str,
    given: Option<String>,
    cwd: Option<&Path>,
) -> Result<PathBuf> {
    if let Some(given) = given.filter(|g| !g.is_empty()) {
        let absolute = std::path::absolute(&given)
            .with_context(|| format!("cannot make the root path {given} absolute"))?;
        if !absolute.is_dir() {
            bail!("the root {} is not a directory", absolute.display());
        }
        return Ok(absolute);
    }
    let book_root = PathBuf::from(book_root);
    let in_worktree = cwd.and_then(|cwd| same_place_in_worktree(&book_root, cwd));
    Ok(match in_worktree {
        Some(root) if !same_dir(&root, &book_root) => root,
        _ => book_root,
    })
}

/// Where `book_root` sits inside the worktree that holds `cwd`, when both belong to one repo.
fn same_place_in_worktree(book_root: &Path, cwd: &Path) -> Option<PathBuf> {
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
    root.is_dir().then_some(root)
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
