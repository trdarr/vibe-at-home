//! `install-skill`: the vibe-at-home skill in the home folder, so a new
//! agent session (Codex or Claude) can start an app before there's a repo.
//! The skill is the template's .vibe-at-home/ (SKILL.md plus platform.md);
//! app repos carry their own copy, linked from .agents/skills and
//! .claude/skills.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::app::PLATFORM_DIR;
use crate::source::{File, Source, write_files};
use crate::util::step;

const NAME: &str = "vibe-at-home";

/// ~/.agents/skills/vibe-at-home: where Codex looks for a user's skills.
pub fn home_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".agents/skills").join(NAME))
}

pub fn install() -> Result<()> {
    let home = dirs::home_dir().context("no home folder")?;
    let dir = home_dir().context("no home folder")?;
    if let Ok(meta) = std::fs::symlink_metadata(&dir)
        && (meta.is_symlink() || !dir.join("REVISION").is_file())
    {
        bail!("{} exists but wasn't installed by vibe-at-home; not touching it", dir.display());
    }

    let source = Source::from_env();
    step(&format!("reading the skill from {}", source.describe()));
    let revision = source.revision(&source.head()?)?;
    let files: Vec<File> = source
        .template(&revision)?
        .into_iter()
        .filter(|f| f.path.starts_with(PLATFORM_DIR) && f.path.file_name() != Some("REVISION".as_ref()))
        .filter_map(|f| {
            let path = f.path.strip_prefix(PLATFORM_DIR).ok()?.to_path_buf();
            Some(File { path, ..f })
        })
        .collect();
    if !files.iter().any(|f| f.path == Path::new("SKILL.md")) {
        bail!("the platform has no skill at this revision");
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    write_files(&files, &dir, |_| true)?;
    std::fs::write(dir.join("REVISION"), format!("{revision}\n"))?;
    println!("Installed the {NAME} skill in {} (for Codex).", dir.display());

    // Claude reads ~/.claude/skills, not ~/.agents: a link, like the repos'.
    if home.join(".claude").is_dir() {
        let link = home.join(".claude/skills").join(NAME);
        let target = Path::new("../../.agents/skills").join(NAME);
        if std::fs::read_link(&link).is_ok_and(|t| t == target) {
            println!("Linked from {} (for Claude).", link.display());
        } else if std::fs::symlink_metadata(&link).is_ok() {
            println!("{} already exists and isn't a link to it: left alone.", link.display());
        } else {
            std::fs::create_dir_all(link.parent().unwrap())?;
            std::os::unix::fs::symlink(&target, &link)?;
            println!("Linked from {} (for Claude).", link.display());
        }
    }
    println!("Start a new agent session to pick it up.");
    Ok(())
}
