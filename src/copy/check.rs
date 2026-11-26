use std::path::Path;
use std::process::Command;

use serde::Serialize;

use super::placeholder::{Match, Matcher, longest_fragment};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Exactly once.
    Found,
    Missing,
    Multiple,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Candidate {
    pub file: String,
    pub line: usize,
}

/// Where an entry's text is in its file and, when it is not there, where else in the repo.
#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub result: Outcome,
    pub count: usize,
    pub lines: Vec<usize>,
    /// Matches elsewhere in the repo, looked for only when the text is missing from its file.
    /// `None` when that search could not run; `error` says why.
    pub candidates: Option<Vec<Candidate>>,
    pub error: Option<String>,
}

/// `root/file` as text, with CRLF line endings read as LF. Refuses a file that a symlink takes
/// outside `root`.
fn read_file(root: &Path, file: &str) -> Result<String, String> {
    let cannot = |e: std::io::Error| format!("cannot read {file}: {e}");
    let path = root.join(file).canonicalize().map_err(cannot)?;
    let inside = root.canonicalize().map_err(cannot)?;
    if !path.starts_with(&inside) {
        return Err(format!(
            "cannot read {file}: a symlink takes it outside the root {}",
            root.display()
        ));
    }
    let bytes = std::fs::read(&path).map_err(cannot)?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// The matches of `matcher` in `root/file`, or why the file could not be read.
fn find_in_file(root: &Path, file: &str, matcher: &Matcher) -> Result<Vec<Match>, String> {
    Ok(matcher.find_all(&read_file(root, file)?))
}

pub fn check(root: &Path, file: &str, text: &str) -> Check {
    let matcher = Matcher::new(text);
    let (matches, mut errors) = match matcher
        .as_ref()
        .map_err(String::clone)
        .and_then(|m| find_in_file(root, file, m))
    {
        Ok(matches) => (matches, Vec::new()),
        Err(e) => (Vec::new(), vec![e]),
    };
    let result = match matches.len() {
        0 => Outcome::Missing,
        1 => Outcome::Found,
        _ => Outcome::Multiple,
    };
    let candidates = if let (Outcome::Missing, Ok(matcher)) = (result, &matcher) {
        match search_repo(root, text, matcher) {
            Ok(candidates) => Some(candidates),
            Err(e) => {
                errors.push(format!("no repo search: {e}"));
                None
            }
        }
    } else {
        Some(Vec::new())
    };
    Check {
        result,
        count: matches.len(),
        lines: matches.iter().map(|m| m.line).collect(),
        candidates,
        error: (!errors.is_empty()).then(|| errors.join("; ")),
    }
}

/// Every match of `text` in the files under `root` that git knows or would track: `git grep`
/// narrows the files with the longest literal fragment, and the full match confirms each one.
/// `grep.fullName=false` keeps the listed paths relative to `root` when it is below the
/// repo's top level, whatever the user's config says.
fn search_repo(root: &Path, text: &str, matcher: &Matcher) -> Result<Vec<Candidate>, String> {
    let Some(fragment) = longest_fragment(text) else {
        return Err("the text has no wording outside its placeholders to search for".to_owned());
    };
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "grep.fullName=false",
            "-c",
            "grep.fallbackToNoIndex=false",
            "grep",
            "--no-color",
            "-l",
            "-z",
            "-F",
            "-I",
            "--untracked",
            "-e",
        ])
        .arg(&fragment)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    match out.status.code() {
        Some(0) => {}
        Some(1) => return Ok(Vec::new()),
        _ => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let reason = stderr.lines().next().unwrap_or("").trim();
            return Err(format!("git grep failed in {}: {reason}", root.display()));
        }
    }
    let mut candidates = Vec::new();
    for file in String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| !f.is_empty())
    {
        if let Ok(matches) = find_in_file(root, file, matcher) {
            candidates.extend(matches.into_iter().map(|m| Candidate {
                file: file.to_owned(),
                line: m.line,
            }));
        }
    }
    candidates.sort();
    Ok(candidates)
}

/// "line 4" or "lines 4, 9".
pub fn lines_phrase(lines: &[usize]) -> String {
    let list: Vec<String> = lines.iter().map(usize::to_string).collect();
    match lines.len() {
        1 => format!("line {}", list[0]),
        _ => format!("lines {}", list.join(", ")),
    }
}

/// Why `new_text` cannot be recorded as applied to `root/file`: it must be there exactly once,
/// and `old_text` must be gone, apart from matches contained in a match of the new text. Empty
/// when it can.
pub fn applied_problems(root: &Path, file: &str, old_text: &str, new_text: &str) -> Vec<String> {
    let contents = match read_file(root, file) {
        Ok(contents) => contents,
        Err(e) => return vec![e],
    };
    let (old_matcher, new_matcher) = match (Matcher::new(old_text), Matcher::new(new_text)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(e), _) | (_, Err(e)) => return vec![e],
    };
    let new = new_matcher.find_all(&contents);
    let mut problems = Vec::new();
    match new.len() {
        0 => problems.push(format!("the new text is not in {file}")),
        1 => {}
        n => problems.push(format!(
            "the new text is in {file} {n} times ({})",
            lines_phrase(&new.iter().map(|m| m.line).collect::<Vec<_>>())
        )),
    }
    if old_text != new_text {
        let old: Vec<usize> = old_matcher
            .find_all(&contents)
            .iter()
            .filter(|m| !new.iter().any(|n| n.contains(m)))
            .map(|m| m.line)
            .collect();
        if !old.is_empty() {
            problems.push(format!(
                "the old text is still in {file} ({})",
                lines_phrase(&old)
            ));
        }
    }
    problems
}
