//! The tg-orchestrate Claude Code skill, built into the binary so `tg skill install` can put the
//! version that matches this tg where Claude Code finds it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub const NAME: &str = "tg-orchestrate";

/// Every file of the skill, as `(file name, contents)`.
pub const FILES: [(&str, &str); 3] = [
    (
        "SKILL.md",
        include_str!("../skills/tg-orchestrate/SKILL.md"),
    ),
    (
        "prompts.md",
        include_str!("../skills/tg-orchestrate/prompts.md"),
    ),
    (
        "pr-pass.js",
        include_str!("../skills/tg-orchestrate/pr-pass.js"),
    ),
];

/// Where Claude Code looks for personal skills: `$CLAUDE_CONFIG_DIR/skills`, or
/// `~/.claude/skills`.
pub fn default_dir() -> Result<PathBuf> {
    if let Some(config) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(config).join("skills"));
    }
    let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
        bail!("cannot find your skills directory: set HOME, or pass --dir");
    };
    Ok(PathBuf::from(home).join(".claude").join("skills"))
}

/// Writes the skill to `<skills_dir>/tg-orchestrate`. Refuses to touch anything already there
/// unless `force`, which replaces it, a symlink included.
pub fn install(skills_dir: &Path, force: bool) -> Result<PathBuf> {
    let target = skills_dir.join(NAME);
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if !force {
            bail!(
                "{} already exists; pass --force to replace it",
                target.display()
            );
        }
        let removed = if meta.is_dir() {
            fs::remove_dir_all(&target)
        } else {
            fs::remove_file(&target)
        };
        removed.with_context(|| format!("cannot replace {}", target.display()))?;
    }
    fs::create_dir_all(&target).with_context(|| format!("cannot create {}", target.display()))?;
    for (name, contents) in FILES {
        let path = target.join(name);
        fs::write(&path, contents).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(target)
}
